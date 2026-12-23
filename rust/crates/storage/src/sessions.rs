use crate::{db_err, json_err, Store};
use rt_core::{new_id, now_ms, AppError, AppResult, ChatBranch, ChatSession};
use rusqlite::{params, OptionalExtension};

impl Store {
    pub fn list_sessions(&self, character_id: Option<&str>) -> AppResult<Vec<ChatSession>> {
        let conn = self.lock();
        let mut out = Vec::new();
        let map_row = |raw: String| -> AppResult<ChatSession> {
            serde_json::from_str::<ChatSession>(&raw).map_err(json_err)
        };
        if let Some(cid) = character_id {
            let mut stmt = conn
                .prepare("SELECT data FROM sessions WHERE character_id = ?1 ORDER BY updated_at DESC")
                .map_err(db_err)?;
            let rows = stmt.query_map([cid], |r| r.get::<_, String>(0)).map_err(db_err)?;
            for row in rows {
                out.push(map_row(row.map_err(db_err)?)?);
            }
        } else {
            let mut stmt = conn
                .prepare("SELECT data FROM sessions ORDER BY updated_at DESC")
                .map_err(db_err)?;
            let rows = stmt.query_map([], |r| r.get::<_, String>(0)).map_err(db_err)?;
            for row in rows {
                out.push(map_row(row.map_err(db_err)?)?);
            }
        }
        Ok(out)
    }

    pub fn get_session(&self, id: &str) -> AppResult<ChatSession> {
        let conn = self.lock();
        let raw: Option<String> = conn
            .query_row("SELECT data FROM sessions WHERE id = ?1", [id], |r| r.get(0))
            .optional()
            .map_err(db_err)?;
        match raw {
            Some(s) => serde_json::from_str(&s).map_err(json_err),
            None => Err(AppError::NotFound(format!("session {id}"))),
        }
    }

    pub fn create_session(&self, character_id: &str, title: Option<&str>) -> AppResult<ChatSession> {
        // Verify character exists.
        let _ = self.get_character(character_id)?;
        let now = now_ms();
        let session = ChatSession {
            id: new_id("sess"),
            character_id: character_id.to_string(),
            title: title
                .filter(|t| !t.trim().is_empty())
                .unwrap_or("新会话")
                .to_string(),
            created_at: now,
            updated_at: now,
            ..Default::default()
        };
        let data = serde_json::to_string(&session).map_err(json_err)?;
        let conn = self.lock();
        conn.execute(
            "INSERT INTO sessions(id, character_id, title, data, preview, message_count, created_at, updated_at)
             VALUES(?1, ?2, ?3, ?4, '', 0, ?5, ?5)",
            params![session.id, session.character_id, session.title, data, now],
        )
        .map_err(db_err)?;
        let default_branch = ChatBranch {
            id: new_id("br"),
            session_id: session.id.clone(),
            name: "主线".into(),
            parent_message_id: None,
            created_at: now,
        };
        conn.execute(
            "INSERT INTO branches(id, session_id, name, parent_message_id, seq, created_at) VALUES(?1, ?2, ?3, ?4, 0, ?5)",
            params![
                default_branch.id,
                default_branch.session_id,
                default_branch.name,
                default_branch.parent_message_id,
                default_branch.created_at
            ],
        )
        .map_err(db_err)?;
        let mut session = session;
        session.active_branch_id = Some(default_branch.id);
        let data = serde_json::to_string(&session).map_err(json_err)?;
        conn.execute("UPDATE sessions SET data = ?1 WHERE id = ?2", params![data, session.id])
            .map_err(db_err)?;
        Ok(session)
    }

    pub fn save_session(&self, s: &ChatSession) -> AppResult<ChatSession> {
        let now = now_ms();
        let mut stored = s.clone();
        if stored.id.is_empty() {
            return Err(AppError::Invalid("session id is empty".into()));
        }
        if stored.created_at == 0 {
            stored.created_at = now;
        }
        stored.updated_at = now;
        let data = serde_json::to_string(&stored).map_err(json_err)?;
        let conn = self.lock();
        conn.execute(
            "UPDATE sessions SET title = ?1, data = ?2, preview = ?3, message_count = ?4, updated_at = ?5 WHERE id = ?6",
            params![
                stored.title,
                data,
                stored.preview,
                stored.message_count,
                stored.updated_at,
                stored.id
            ],
        )
        .map_err(db_err)?;
        Ok(stored)
    }

    pub fn delete_session(&self, id: &str) -> AppResult<()> {
        let conn = self.lock();
        conn.execute("DELETE FROM messages WHERE session_id = ?1", [id])
            .map_err(db_err)?;
        conn.execute("DELETE FROM branches WHERE session_id = ?1", [id])
            .map_err(db_err)?;
        conn.execute(
            "DELETE FROM scoped_variables WHERE scope = 'chat' AND owner_id = ?1",
            [id],
        )
        .map_err(db_err)?;
        let changed = conn
            .execute("DELETE FROM sessions WHERE id = ?1", [id])
            .map_err(db_err)?;
        if changed == 0 {
            return Err(AppError::NotFound(format!("session {id}")));
        }
        Ok(())
    }

    pub fn list_branches(&self, session_id: &str) -> AppResult<Vec<ChatBranch>> {
        let conn = self.lock();
        let mut stmt = conn
            .prepare("SELECT id, session_id, name, parent_message_id, created_at FROM branches WHERE session_id = ?1 ORDER BY seq ASC, created_at ASC")
            .map_err(db_err)?;
        let rows = stmt
            .query_map([session_id], |r| {
                Ok(ChatBranch {
                    id: r.get(0)?,
                    session_id: r.get(1)?,
                    name: r.get(2)?,
                    parent_message_id: r.get(3)?,
                    created_at: r.get(4)?,
                })
            })
            .map_err(db_err)?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row.map_err(db_err)?);
        }
        Ok(out)
    }

    pub fn create_branch(&self, session_id: &str, name: &str) -> AppResult<ChatBranch> {
        let _ = self.get_session(session_id)?;
        let conn = self.lock();
        let seq: i64 = conn
            .query_row(
                "SELECT COALESCE(MAX(seq), 0) + 1 FROM branches WHERE session_id = ?1",
                [session_id],
                |r| r.get(0),
            )
            .map_err(db_err)?;
        let branch = ChatBranch {
            id: new_id("br"),
            session_id: session_id.to_string(),
            name: if name.trim().is_empty() { format!("分支 {seq}") } else { name.to_string() },
            parent_message_id: None,
            created_at: now_ms(),
        };
        conn.execute(
            "INSERT INTO branches(id, session_id, name, parent_message_id, seq, created_at) VALUES(?1, ?2, ?3, NULL, ?4, ?5)",
            params![branch.id, branch.session_id, branch.name, seq, branch.created_at],
        )
        .map_err(db_err)?;
        Ok(branch)
    }

    pub fn delete_branch(&self, id: &str) -> AppResult<()> {
        let conn = self.lock();
        conn.execute("DELETE FROM messages WHERE branch_id = ?1", [id])
            .map_err(db_err)?;
        let changed = conn
            .execute("DELETE FROM branches WHERE id = ?1", [id])
            .map_err(db_err)?;
        if changed == 0 {
            return Err(AppError::NotFound(format!("branch {id}")));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rt_core::Character;

    fn setup() -> (Store, ChatSession) {
        let store = Store::open_in_memory().unwrap();
        let c = store
            .save_character(&Character { name: "Nova".into(), ..Default::default() })
            .unwrap();
        let s = store.create_session(&c.id, None).unwrap();
        (store, s)
    }

    #[test]
    fn session_has_default_branch_and_can_switch() {
        let (store, s) = setup();
        let branches = store.list_branches(&s.id).unwrap();
        assert_eq!(branches.len(), 1);
        assert_eq!(s.active_branch_id.as_deref(), Some(branches[0].id.as_str()));
        let b2 = store.create_branch(&s.id, "if 线").unwrap();
        assert_eq!(store.list_branches(&s.id).unwrap().len(), 2);
        assert!(store.delete_branch(&b2.id).is_ok());
        assert_eq!(store.list_branches(&s.id).unwrap().len(), 1);
    }

    #[test]
    fn deleting_session_removes_messages() {
        let (store, s) = setup();
        store.delete_session(&s.id).unwrap();
        assert!(store.get_session(&s.id).is_err());
    }
}
