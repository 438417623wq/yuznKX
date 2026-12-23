use crate::{db_err, json_err, Store};
use rt_core::{new_id, now_ms, AppError, AppResult, ChatListPage, ChatMessage};
use rusqlite::{params, OptionalExtension, Row};
use serde_json::Value;

pub struct MessagePageQuery {
    pub session_id: String,
    pub branch_id: Option<String>,
    pub before_seq: Option<i64>,
    pub limit: i64,
}

fn row_to_message(r: &Row<'_>) -> rusqlite::Result<ChatMessage> {
    let swipes: String = r.get(5)?;
    let variables: String = r.get(7)?;
    let vars_by_swipe: String = r.get(8)?;
    Ok(ChatMessage {
        id: r.get(0)?,
        session_id: r.get(1)?,
        branch_id: r.get(2)?,
        role: r.get(3)?,
        content: r.get(4)?,
        swipes: serde_json::from_str(&swipes).unwrap_or_default(),
        swipe_id: r.get::<_, i64>(6)? as usize,
        variables: serde_json::from_str(&variables).unwrap_or(Value::Object(Default::default())),
        variables_by_swipe: serde_json::from_str(&vars_by_swipe).unwrap_or_default(),
        hidden: r.get::<_, i64>(9)? != 0,
        created_at: r.get(10)?,
        updated_at: r.get(11)?,
    })
}

const MSG_COLS: &str = "id, session_id, branch_id, role, content, swipes, swipe_id, variables, variables_by_swipe, hidden, created_at, updated_at";

impl Store {
    pub fn list_messages(
        &self,
        session_id: &str,
        branch_id: &str,
        before_seq: Option<i64>,
        limit: i64,
    ) -> AppResult<ChatListPage> {
        let limit = limit.clamp(1, 500);
        let conn = self.lock();
        let total: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM messages WHERE session_id = ?1 AND branch_id = ?2",
                params![session_id, branch_id],
                |r| r.get(0),
            )
            .map_err(db_err)?;
        let sql = format!(
            "SELECT {MSG_COLS}, seq FROM messages WHERE session_id = ?1 AND branch_id = ?2 AND (?3 IS NULL OR seq < ?3) ORDER BY seq DESC LIMIT ?4"
        );
        let mut stmt = conn.prepare(&sql).map_err(db_err)?;
        let rows = stmt
            .query_map(params![session_id, branch_id, before_seq, limit + 1], row_to_message)
            .map_err(db_err)?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row.map_err(db_err)?);
        }
        let has_more = out.len() as i64 > limit;
        if has_more {
            out.truncate(limit as usize);
        }
        out.reverse();
        Ok(ChatListPage {
            messages: out,
            total,
            has_more,
        })
    }

    pub fn list_messages_with_seq(
        &self,
        session_id: &str,
        branch_id: &str,
    ) -> AppResult<Vec<(i64, ChatMessage)>> {
        let conn = self.lock();
        let sql = format!("SELECT {MSG_COLS}, seq FROM messages WHERE session_id = ?1 AND branch_id = ?2 ORDER BY seq ASC");
        let mut stmt = conn.prepare(&sql).map_err(db_err)?;
        let rows = stmt
            .query_map(params![session_id, branch_id], |r| {
                Ok((r.get::<_, i64>(12)?, row_to_message(r)?))
            })
            .map_err(db_err)?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row.map_err(db_err)?);
        }
        Ok(out)
    }

    pub fn get_message(&self, id: &str) -> AppResult<ChatMessage> {
        let conn = self.lock();
        let sql = format!("SELECT {MSG_COLS} FROM messages WHERE id = ?1");
        conn.query_row(&sql, [id], row_to_message)
            .optional()
            .map_err(db_err)?
            .ok_or_else(|| AppError::NotFound(format!("message {id}")))
    }

    pub fn append_message(&self, session_id: &str, branch_id: &str, msg: &mut ChatMessage) -> AppResult<ChatMessage> {
        let conn = self.lock();
        let seq: i64 = conn
            .query_row(
                "SELECT COALESCE(MAX(seq), 0) + 1 FROM messages WHERE session_id = ?1 AND branch_id = ?2",
                params![session_id, branch_id],
                |r| r.get(0),
            )
            .map_err(db_err)?;
        let now = now_ms();
        if msg.id.is_empty() {
            msg.id = new_id("msg");
        }
        msg.session_id = session_id.to_string();
        msg.branch_id = branch_id.to_string();
        if msg.created_at == 0 {
            msg.created_at = now;
        }
        msg.updated_at = now;
        if msg.swipes.is_empty() {
            msg.swipes = vec![msg.content.clone()];
        }
        if msg.variables_by_swipe.is_empty() {
            msg.variables_by_swipe = vec![msg.variables.clone(); msg.swipes.len()];
        }
        if msg.swipe_id >= msg.swipes.len() {
            msg.swipe_id = msg.swipes.len().saturating_sub(1);
        }
        msg.content = msg.swipes.get(msg.swipe_id).cloned().unwrap_or_default();
        let stored = msg.clone();
        conn.execute(
            r#"INSERT INTO messages(id, session_id, branch_id, role, content, swipes, swipe_id, variables, variables_by_swipe, hidden, seq, created_at, updated_at)
               VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)"#,
            params![
                stored.id,
                stored.session_id,
                stored.branch_id,
                stored.role,
                stored.content,
                serde_json::to_string(&stored.swipes).map_err(json_err)?,
                stored.swipe_id as i64,
                serde_json::to_string(&stored.variables).map_err(json_err)?,
                serde_json::to_string(&stored.variables_by_swipe).map_err(json_err)?,
                stored.hidden as i64,
                seq,
                stored.created_at,
                stored.updated_at
            ],
        )
        .map_err(db_err)?;
        drop(conn);
        self.refresh_session_summary(session_id)?;
        Ok(stored)
    }

    pub fn update_message(&self, msg: &ChatMessage) -> AppResult<ChatMessage> {
        let mut stored = msg.clone();
        if stored.swipes.is_empty() {
            stored.swipes = vec![stored.content.clone()];
        }
        if stored.variables_by_swipe.len() < stored.swipes.len() {
            stored
                .variables_by_swipe
                .resize(stored.swipes.len(), Value::Object(Default::default()));
        }
        if stored.variables_by_swipe.len() > stored.swipes.len() {
            stored.variables_by_swipe.truncate(stored.swipes.len());
        }
        if stored.swipe_id >= stored.swipes.len() {
            stored.swipe_id = stored.swipes.len().saturating_sub(1);
        }
        stored.content = stored
            .swipes
            .get(stored.swipe_id)
            .cloned()
            .unwrap_or_else(|| stored.content.clone());
        stored.variables = stored
            .variables_by_swipe
            .get(stored.swipe_id)
            .cloned()
            .unwrap_or_else(|| stored.variables.clone());
        stored.updated_at = now_ms();
        let conn = self.lock();
        conn.execute(
            r#"UPDATE messages SET role = ?1, content = ?2, swipes = ?3, swipe_id = ?4, variables = ?5, variables_by_swipe = ?6, hidden = ?7, updated_at = ?8 WHERE id = ?9"#,
            params![
                stored.role,
                stored.content,
                serde_json::to_string(&stored.swipes).map_err(json_err)?,
                stored.swipe_id as i64,
                serde_json::to_string(&stored.variables).map_err(json_err)?,
                serde_json::to_string(&stored.variables_by_swipe).map_err(json_err)?,
                stored.hidden as i64,
                stored.updated_at,
                stored.id
            ],
        )
        .map_err(db_err)?;
        drop(conn);
        self.refresh_session_summary(&stored.session_id)?;
        Ok(stored)
    }

    /// Streaming delta write without rewriting full JSON columns each token batch.
    pub fn append_stream_delta(&self, message_id: &str, delta: &str) -> AppResult<()> {
        let conn = self.lock();
        let row: Option<(String, i64, String)> = conn
            .query_row(
                "SELECT content, swipe_id, swipes FROM messages WHERE id = ?1",
                [message_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()
            .map_err(db_err)?;
        let (content, swipe_id, swipes_raw) = row.ok_or_else(|| AppError::NotFound(format!("message {message_id}")))?;
        let mut swipes: Vec<String> = serde_json::from_str(&swipes_raw).unwrap_or_default();
        let new_content = format!("{content}{delta}");
        let idx = swipe_id as usize;
        if idx < swipes.len() {
            swipes[idx] = new_content.clone();
        } else if swipes.is_empty() {
            swipes.push(new_content.clone());
        }
        conn.execute(
            "UPDATE messages SET content = ?1, swipes = ?2, updated_at = ?3 WHERE id = ?4",
            params![
                new_content,
                serde_json::to_string(&swipes).map_err(json_err)?,
                now_ms(),
                message_id
            ],
        )
        .map_err(db_err)?;
        Ok(())
    }

    pub fn delete_message(&self, id: &str) -> AppResult<()> {
        let conn = self.lock();
        let session_id: Option<String> = conn
            .query_row("SELECT session_id FROM messages WHERE id = ?1", [id], |r| r.get(0))
            .optional()
            .map_err(db_err)?;
        let session_id = session_id.ok_or_else(|| AppError::NotFound(format!("message {id}")))?;
        conn.execute("DELETE FROM messages WHERE id = ?1", [id])
            .map_err(db_err)?;
        drop(conn);
        self.refresh_session_summary(&session_id)?;
        Ok(())
    }

    pub fn delete_messages_from(&self, session_id: &str, branch_id: &str, from_seq: i64) -> AppResult<usize> {
        let conn = self.lock();
        let changed = conn
            .execute(
                "DELETE FROM messages WHERE session_id = ?1 AND branch_id = ?2 AND seq >= ?3",
                params![session_id, branch_id, from_seq],
            )
            .map_err(db_err)?;
        drop(conn);
        self.refresh_session_summary(session_id)?;
        Ok(changed)
    }

    pub fn refresh_session_summary(&self, session_id: &str) -> AppResult<()> {
        let conn = self.lock();
        let active: Option<String> = conn
            .query_row(
                "SELECT active_branch_id FROM (SELECT json_extract(data, '$.active_branch_id') AS active_branch_id FROM sessions WHERE id = ?1)",
                [session_id],
                |r| r.get(0),
            )
            .optional()
            .map_err(db_err)?;
        let branch_id: Option<String> = active.or_else(|| {
            conn.query_row(
                "SELECT id FROM branches WHERE session_id = ?1 ORDER BY seq ASC LIMIT 1",
                [session_id],
                |r| r.get(0),
            )
            .optional()
            .ok()
            .flatten()
        });
        let (count, preview): (i64, String) = match branch_id {
            Some(bid) => {
                let count: i64 = conn
                    .query_row(
                        "SELECT COUNT(*) FROM messages WHERE session_id = ?1 AND branch_id = ?2",
                        params![session_id, bid],
                        |r| r.get(0),
                    )
                    .unwrap_or(0);
                let preview: String = conn
                    .query_row(
                        "SELECT content FROM messages WHERE session_id = ?1 AND branch_id = ?2 AND hidden = 0 ORDER BY seq DESC LIMIT 1",
                        params![session_id, bid],
                        |r| r.get(0),
                    )
                    .optional()
                    .map_err(db_err)?
                    .unwrap_or_default();
                (count, preview)
            }
            None => (0, String::new()),
        };
        let preview = rt_core::truncate_chars(&preview.replace('\n', " "), 60);
        conn.execute(
            "UPDATE sessions SET message_count = ?1, preview = ?2 WHERE id = ?3",
            params![count, preview, session_id],
        )
        .map_err(db_err)?;
        // Keep JSON blob summary in sync too.
        let raw: Option<String> = conn
            .query_row("SELECT data FROM sessions WHERE id = ?1", [session_id], |r| r.get(0))
            .optional()
            .map_err(db_err)?;
        if let Some(raw) = raw {
            if let Ok(mut s) = serde_json::from_str::<rt_core::ChatSession>(&raw) {
                s.message_count = count as i32;
                s.preview = preview;
                if let Ok(data) = serde_json::to_string(&s) {
                    conn.execute("UPDATE sessions SET data = ?1 WHERE id = ?2", params![data, session_id])
                        .map_err(db_err)?;
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rt_core::Character;

    fn setup() -> (Store, String, String) {
        let store = Store::open_in_memory().unwrap();
        let c = store.save_character(&Character { name: "Nova".into(), ..Default::default() }).unwrap();
        let s = store.create_session(&c.id, None).unwrap();
        let branch = s.active_branch_id.unwrap();
        (store, s.id, branch)
    }

    #[test]
    fn pagination_returns_latest_tail_and_has_more() {
        let (store, sid, bid) = setup();
        for i in 0..10 {
            let mut m = ChatMessage { role: "user".into(), content: format!("m{i}"), ..Default::default() };
            store.append_message(&sid, &bid, &mut m).unwrap();
        }
        let page = store.list_messages(&sid, &bid, None, 4).unwrap();
        assert_eq!(page.messages.len(), 4);
        assert!(page.has_more);
        assert_eq!(page.messages.last().unwrap().content, "m9");
        let older = store.list_messages(&sid, &bid, Some(7), 10).unwrap();
        assert_eq!(older.messages.len(), 6);
        assert_eq!(older.messages[0].content, "m0");
    }

    #[test]
    fn swipes_and_variables_are_isolated_per_swipe() {
        let (store, sid, bid) = setup();
        let mut m = ChatMessage {
            role: "assistant".into(),
            content: "a".into(),
            swipes: vec!["a".into(), "b".into()],
            swipe_id: 0,
            variables_by_swipe: vec![serde_json::json!({"hp": 10}), serde_json::json!({"hp": 20})],
            ..Default::default()
        };
        let mut stored = store.append_message(&sid, &bid, &mut m).unwrap();
        stored.swipe_id = 1;
        let stored = store.update_message(&stored).unwrap();
        assert_eq!(stored.content, "b");
        assert_eq!(stored.variables["hp"], 20);
        let reloaded = store.get_message(&stored.id).unwrap();
        assert_eq!(reloaded.variables["hp"], 20);
    }

    #[test]
    fn streaming_delta_updates_active_swipe() {
        let (store, sid, bid) = setup();
        let mut m = ChatMessage { role: "assistant".into(), content: "".into(), swipes: vec!["".into()], ..Default::default() };
        let stored = store.append_message(&sid, &bid, &mut m).unwrap();
        store.append_stream_delta(&stored.id, "Hel").unwrap();
        store.append_stream_delta(&stored.id, "lo").unwrap();
        let reloaded = store.get_message(&stored.id).unwrap();
        assert_eq!(reloaded.content, "Hello");
        assert_eq!(reloaded.swipes[0], "Hello");
    }
}
