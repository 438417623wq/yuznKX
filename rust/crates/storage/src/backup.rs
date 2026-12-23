use crate::{db_err, Store};
use rt_core::{now_ms, AppError, AppResult, BackupPayload};
use rusqlite::params;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImportMode {
    /// Merge or overwrite by matching ids.
    Merge,
    /// Only commit if the database has no user data.
    EmptyOnly,
}

impl Store {
    pub fn export_backup(&self) -> AppResult<BackupPayload> {
        let mut payload = BackupPayload {
            version: 2,
            exported_at: now_ms(),
            characters: self.list_characters()?,
            sessions: self.list_sessions(None)?,
            messages: Vec::new(),
            branches: Vec::new(),
            personas: self.list_personas()?,
            presets: self.list_presets()?,
            worldbooks: self.list_worldbooks()?,
            regex_scripts: self.list_regex_scripts()?,
            connections: self.list_connections()?,
            settings: self.get_settings()?,
            global_variables: self.get_global_variables()?,
            scoped_variables: Vec::new(),
        };
        // Collect all branch ids first while holding the lock once, then release before querying messages.
        let mut branch_ids: Vec<(String, String)> = Vec::new();
        {
            let conn = self.lock();
            let mut stmt = conn
                .prepare("SELECT session_id, id FROM branches ORDER BY seq ASC, created_at ASC")
                .map_err(db_err)?;
            let rows = stmt
                .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
                .map_err(db_err)?;
            for row in rows {
                branch_ids.push(row.map_err(db_err)?);
            }
        }
        for s in &payload.sessions {
            payload.branches.extend(self.list_branches(&s.id)?);
        }
        for (session_id, branch_id) in &branch_ids {
            if let Ok(list) = self.list_messages_with_seq(session_id, branch_id) {
                payload.messages.extend(list.into_iter().map(|(_, m)| m));
            }
        }
        // Scoped variables across all scopes.
        {
            let conn = self.lock();
            let mut stmt = conn
                .prepare("SELECT scope, owner_id, key, value, updated_at FROM scoped_variables")
                .map_err(db_err)?;
            let rows = stmt
                .query_map([], |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                        r.get::<_, String>(3)?,
                        r.get::<_, i64>(4)?,
                    ))
                })
                .map_err(db_err)?;
            for row in rows {
                let (scope, owner_id, key, value, updated_at) = row.map_err(db_err)?;
                payload.scoped_variables.push(rt_core::ScopedVariable {
                    scope,
                    owner_id,
                    key,
                    value: serde_json::from_str(&value).unwrap_or(serde_json::Value::Null),
                    updated_at,
                });
            }
        }
        Ok(payload)
    }

    pub fn import_backup(&self, payload: &BackupPayload, mode: ImportMode) -> AppResult<()> {
        match mode {
            ImportMode::EmptyOnly => {
                let stats = self.stats()?;
                let has_data = ["characters", "sessions", "messages", "presets", "worldbooks"]
                    .iter()
                    .any(|k| stats[*k].as_i64().unwrap_or(0) > 0);
                if has_data {
                    return Err(AppError::Conflict("target database is not empty".into()));
                }
            }
            ImportMode::Merge => {}
        }
        let mut conn = self.lock();
        let tx = conn.transaction().map_err(db_err)?;
        for c in &payload.characters {
            let data = serde_json::to_string(c)?;
            tx.execute(
                "INSERT OR REPLACE INTO characters(id, name, data, created_at, updated_at) VALUES(?1, ?2, ?3, ?4, ?5)",
                params![c.id, c.name, data, c.created_at, c.updated_at],
            )
            .map_err(db_err)?;
        }
        for s in &payload.sessions {
            let data = serde_json::to_string(s)?;
            tx.execute(
                "INSERT OR REPLACE INTO sessions(id, character_id, title, data, preview, message_count, created_at, updated_at) VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![s.id, s.character_id, s.title, data, s.preview, s.message_count, s.created_at, s.updated_at],
            )
            .map_err(db_err)?;
        }
        for (idx, b) in payload.branches.iter().enumerate() {
            tx.execute(
                "INSERT OR REPLACE INTO branches(id, session_id, name, parent_message_id, seq, created_at) VALUES(?1, ?2, ?3, ?4, ?5, ?6)",
                params![b.id, b.session_id, b.name, b.parent_message_id, idx as i64, b.created_at],
            )
            .map_err(db_err)?;
        }
        // Preserve message ordering: regroup by branch in payload order.
        let mut seq_map: std::collections::HashMap<String, i64> = std::collections::HashMap::new();
        for m in &payload.messages {
            let seq = seq_map.entry(m.branch_id.clone()).or_insert(0);
            *seq += 1;
            tx.execute(
                r#"INSERT OR REPLACE INTO messages(id, session_id, branch_id, role, content, swipes, swipe_id, variables, variables_by_swipe, hidden, seq, created_at, updated_at)
                   VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)"#,
                params![
                    m.id,
                    m.session_id,
                    m.branch_id,
                    m.role,
                    m.content,
                    serde_json::to_string(&m.swipes)?,
                    m.swipe_id as i64,
                    serde_json::to_string(&m.variables)?,
                    serde_json::to_string(&m.variables_by_swipe)?,
                    m.hidden as i64,
                    *seq,
                    m.created_at,
                    m.updated_at
                ],
            )
            .map_err(db_err)?;
        }
        for p in &payload.personas {
            let data = serde_json::to_string(p)?;
            tx.execute(
                "INSERT OR REPLACE INTO personas(id, name, data, created_at, updated_at) VALUES(?1, ?2, ?3, ?4, ?5)",
                params![p.id, p.name, data, p.created_at, p.updated_at],
            )
            .map_err(db_err)?;
        }
        for p in &payload.presets {
            tx.execute(
                "INSERT OR REPLACE INTO presets(id, name, data, raw, created_at, updated_at) VALUES(?1, ?2, ?3, ?4, ?5, ?6)",
                params![
                    p.id,
                    p.name,
                    serde_json::to_string(&p.data)?,
                    serde_json::to_string(&p.raw)?,
                    p.created_at,
                    p.updated_at
                ],
            )
            .map_err(db_err)?;
        }
        for w in &payload.worldbooks {
            tx.execute(
                "INSERT OR REPLACE INTO worldbooks(id, name, description, entries, raw, created_at, updated_at) VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![
                    w.id,
                    w.name,
                    w.description,
                    serde_json::to_string(&w.entries)?,
                    serde_json::to_string(&w.raw)?,
                    w.created_at,
                    w.updated_at
                ],
            )
            .map_err(db_err)?;
        }
        for r in &payload.regex_scripts {
            let data = serde_json::to_string(r)?;
            tx.execute(
                "INSERT OR REPLACE INTO regex_scripts(id, name, scope, data, created_at, updated_at) VALUES(?1, ?2, ?3, ?4, ?5, ?5)",
                params![r.id, r.name, r.scope as i64, data, now_ms()],
            )
            .map_err(db_err)?;
        }
        for c in &payload.connections {
            let data = serde_json::to_string(c)?;
            tx.execute(
                "INSERT OR REPLACE INTO connections(id, name, data, created_at, updated_at) VALUES(?1, ?2, ?3, ?4, ?5)",
                params![c.id, c.name, data, c.created_at, c.updated_at],
            )
            .map_err(db_err)?;
        }
        // Settings are only restored when empty to avoid clobbering device preferences unexpectedly.
        if payload.exported_at > 0 && payload.settings.user_name.len() > 0 {
            let existing: Option<String> = tx
                .query_row("SELECT value FROM settings WHERE key = 'app'", [], |r| r.get(0))
                .ok();
            if existing.is_none() {
                tx.execute(
                    "INSERT OR REPLACE INTO settings(key, value) VALUES('app', ?1)",
                    [serde_json::to_string(&payload.settings)?],
                )
                .map_err(db_err)?;
            }
        }
        for g in &payload.global_variables {
            tx.execute(
                "INSERT OR REPLACE INTO global_variables(key, value, updated_at) VALUES(?1, ?2, ?3)",
                params![g.key, serde_json::to_string(&g.value)?, g.updated_at],
            )
            .map_err(db_err)?;
        }
        for v in &payload.scoped_variables {
            tx.execute(
                "INSERT OR REPLACE INTO scoped_variables(scope, owner_id, key, value, updated_at) VALUES(?1, ?2, ?3, ?4, ?5)",
                params![v.scope, v.owner_id, v.key, serde_json::to_string(&v.value)?, v.updated_at],
            )
            .map_err(db_err)?;
        }
        tx.commit().map_err(db_err)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backup_roundtrip_into_empty_store() {
        let src = Store::open_in_memory().unwrap();
        let c = src
            .save_character(&rt_core::Character { name: "Nova".into(), ..Default::default() })
            .unwrap();
        let s = src.create_session(&c.id, Some("trip")).unwrap();
        let bid = s.active_branch_id.clone().unwrap();
        let mut m = rt_core::ChatMessage {
            role: "assistant".into(),
            content: "hello".into(),
            swipes: vec!["hello".into(), "hi".into()],
            swipe_id: 1,
            variables_by_swipe: vec![serde_json::json!({"a": 1}), serde_json::json!({"a": 2})],
            ..Default::default()
        };
        src.append_message(&s.id, &bid, &mut m).unwrap();
        src.set_global_variable("g", &serde_json::json!(1)).unwrap();
        src.set_scoped_variable("chat", &s.id, "hp", &serde_json::json!(7)).unwrap();
        let backup = src.export_backup().unwrap();

        let dst = Store::open_in_memory().unwrap();
        dst.import_backup(&backup, ImportMode::EmptyOnly).unwrap();
        let loaded = dst.get_message(&m.id).unwrap();
        assert_eq!(loaded.content, "hi");
        assert_eq!(loaded.swipe_id, 1);
        assert_eq!(loaded.variables_by_swipe[1]["a"], 2);
        assert_eq!(
            dst.get_scoped_variable("chat", &s.id, "hp").unwrap().unwrap(),
            serde_json::json!(7)
        );
        assert!(dst.import_backup(&backup, ImportMode::EmptyOnly).is_err());
    }
}
