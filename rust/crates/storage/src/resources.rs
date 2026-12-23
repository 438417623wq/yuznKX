use crate::{db_err, json_err, Store};
use rt_core::{
    now_ms, AppError, AppResult, AppSettings, ConnectionProfile, Persona, Preset, RegexScript, Worldbook,
};
use rusqlite::{params, OptionalExtension};

impl Store {
    // ---------- Personas ----------
    pub fn list_personas(&self) -> AppResult<Vec<Persona>> {
        let conn = self.lock();
        let mut stmt = conn
            .prepare("SELECT data FROM personas ORDER BY updated_at DESC")
            .map_err(db_err)?;
        let rows = stmt.query_map([], |r| r.get::<_, String>(0)).map_err(db_err)?;
        let mut out = Vec::new();
        for row in rows {
            out.push(serde_json::from_str(&row.map_err(db_err)?).map_err(json_err)?);
        }
        Ok(out)
    }

    pub fn save_persona(&self, p: &Persona) -> AppResult<Persona> {
        if p.name.trim().is_empty() {
            return Err(AppError::Invalid("persona name is empty".into()));
        }
        let now = now_ms();
        let mut stored = p.clone();
        if stored.id.is_empty() {
            stored.id = rt_core::new_id("persona");
        }
        if stored.created_at == 0 {
            stored.created_at = now;
        }
        stored.updated_at = now;
        let data = serde_json::to_string(&stored).map_err(json_err)?;
        let conn = self.lock();
        conn.execute(
            r#"INSERT INTO personas(id, name, data, created_at, updated_at) VALUES(?1, ?2, ?3, ?4, ?5)
               ON CONFLICT(id) DO UPDATE SET name = excluded.name, data = excluded.data, updated_at = excluded.updated_at"#,
            params![stored.id, stored.name, data, stored.created_at, stored.updated_at],
        )
        .map_err(db_err)?;
        Ok(stored)
    }

    pub fn delete_persona(&self, id: &str) -> AppResult<()> {
        let conn = self.lock();
        let n = conn.execute("DELETE FROM personas WHERE id = ?1", [id]).map_err(db_err)?;
        if n == 0 {
            return Err(AppError::NotFound(format!("persona {id}")));
        }
        Ok(())
    }

    // ---------- Presets ----------
    pub fn list_presets(&self) -> AppResult<Vec<Preset>> {
        let conn = self.lock();
        let mut stmt = conn
            .prepare("SELECT id, name, data, raw, created_at, updated_at FROM presets ORDER BY updated_at DESC")
            .map_err(db_err)?;
        let rows = stmt
            .query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, i64>(4)?,
                    r.get::<_, i64>(5)?,
                ))
            })
            .map_err(db_err)?;
        let mut out = Vec::new();
        for row in rows {
            let (id, name, data, raw, created_at, updated_at) = row.map_err(db_err)?;
            out.push(Preset {
                id,
                name,
                data: serde_json::from_str(&data).unwrap_or_default(),
                raw: serde_json::from_str(&raw).unwrap_or_default(),
                created_at,
                updated_at,
            });
        }
        Ok(out)
    }

    pub fn get_preset(&self, id: &str) -> AppResult<Preset> {
        let conn = self.lock();
        let row: Option<(String, String, String, String, i64, i64)> = conn
            .query_row(
                "SELECT id, name, data, raw, created_at, updated_at FROM presets WHERE id = ?1",
                [id],
                |r| {
                    Ok((
                        r.get(0)?,
                        r.get(1)?,
                        r.get(2)?,
                        r.get(3)?,
                        r.get(4)?,
                        r.get(5)?,
                    ))
                },
            )
            .optional()
            .map_err(db_err)?;
        match row {
            Some((id, name, data, raw, created_at, updated_at)) => Ok(Preset {
                id,
                name,
                data: serde_json::from_str(&data).unwrap_or_default(),
                raw: serde_json::from_str(&raw).unwrap_or_default(),
                created_at,
                updated_at,
            }),
            None => Err(AppError::NotFound(format!("preset {id}"))),
        }
    }

    pub fn save_preset(&self, p: &Preset) -> AppResult<Preset> {
        if p.name.trim().is_empty() {
            return Err(AppError::Invalid("preset name is empty".into()));
        }
        let now = now_ms();
        let mut stored = p.clone();
        if stored.id.is_empty() {
            stored.id = rt_core::new_id("preset");
        }
        if stored.created_at == 0 {
            stored.created_at = now;
        }
        stored.updated_at = now;
        let data = serde_json::to_string(&stored.data).map_err(json_err)?;
        let raw = serde_json::to_string(&stored.raw).map_err(json_err)?;
        let conn = self.lock();
        conn.execute(
            r#"INSERT INTO presets(id, name, data, raw, created_at, updated_at) VALUES(?1, ?2, ?3, ?4, ?5, ?6)
               ON CONFLICT(id) DO UPDATE SET name = excluded.name, data = excluded.data, raw = excluded.raw, updated_at = excluded.updated_at"#,
            params![stored.id, stored.name, data, raw, stored.created_at, stored.updated_at],
        )
        .map_err(db_err)?;
        Ok(stored)
    }

    pub fn delete_preset(&self, id: &str) -> AppResult<()> {
        let conn = self.lock();
        let n = conn.execute("DELETE FROM presets WHERE id = ?1", [id]).map_err(db_err)?;
        if n == 0 {
            return Err(AppError::NotFound(format!("preset {id}")));
        }
        Ok(())
    }

    // ---------- Worldbooks ----------
    pub fn list_worldbooks(&self) -> AppResult<Vec<Worldbook>> {
        let conn = self.lock();
        let mut stmt = conn
            .prepare("SELECT id, name, description, entries, raw, created_at, updated_at FROM worldbooks ORDER BY updated_at DESC")
            .map_err(db_err)?;
        let rows = stmt
            .query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, String>(4)?,
                    r.get::<_, i64>(5)?,
                    r.get::<_, i64>(6)?,
                ))
            })
            .map_err(db_err)?;
        let mut out = Vec::new();
        for row in rows {
            let (id, name, description, entries, raw, created_at, updated_at) = row.map_err(db_err)?;
            out.push(Worldbook {
                id,
                name,
                description,
                entries: serde_json::from_str(&entries).unwrap_or_default(),
                raw: serde_json::from_str(&raw).unwrap_or_default(),
                created_at,
                updated_at,
            });
        }
        Ok(out)
    }

    pub fn get_worldbook(&self, id: &str) -> AppResult<Worldbook> {
        let conn = self.lock();
        let row: Option<(String, String, String, String, String, i64, i64)> = conn
            .query_row(
                "SELECT id, name, description, entries, raw, created_at, updated_at FROM worldbooks WHERE id = ?1",
                [id],
                |r| {
                    Ok((
                        r.get(0)?,
                        r.get(1)?,
                        r.get(2)?,
                        r.get(3)?,
                        r.get(4)?,
                        r.get(5)?,
                        r.get(6)?,
                    ))
                },
            )
            .optional()
            .map_err(db_err)?;
        match row {
            Some((id, name, description, entries, raw, created_at, updated_at)) => Ok(Worldbook {
                id,
                name,
                description,
                entries: serde_json::from_str(&entries).unwrap_or_default(),
                raw: serde_json::from_str(&raw).unwrap_or_default(),
                created_at,
                updated_at,
            }),
            None => Err(AppError::NotFound(format!("worldbook {id}"))),
        }
    }

    pub fn save_worldbook(&self, w: &Worldbook) -> AppResult<Worldbook> {
        if w.name.trim().is_empty() {
            return Err(AppError::Invalid("worldbook name is empty".into()));
        }
        let now = now_ms();
        let mut stored = w.clone();
        if stored.id.is_empty() {
            stored.id = rt_core::new_id("wb");
        }
        if stored.created_at == 0 {
            stored.created_at = now;
        }
        stored.updated_at = now;
        let entries = serde_json::to_string(&stored.entries).map_err(json_err)?;
        let raw = serde_json::to_string(&stored.raw).map_err(json_err)?;
        let conn = self.lock();
        conn.execute(
            r#"INSERT INTO worldbooks(id, name, description, entries, raw, created_at, updated_at) VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7)
               ON CONFLICT(id) DO UPDATE SET name = excluded.name, description = excluded.description, entries = excluded.entries, raw = excluded.raw, updated_at = excluded.updated_at"#,
            params![
                stored.id,
                stored.name,
                stored.description,
                entries,
                raw,
                stored.created_at,
                stored.updated_at
            ],
        )
        .map_err(db_err)?;
        Ok(stored)
    }

    pub fn delete_worldbook(&self, id: &str) -> AppResult<()> {
        let conn = self.lock();
        let n = conn.execute("DELETE FROM worldbooks WHERE id = ?1", [id]).map_err(db_err)?;
        if n == 0 {
            return Err(AppError::NotFound(format!("worldbook {id}")));
        }
        Ok(())
    }

    // ---------- Regex scripts ----------
    pub fn list_regex_scripts(&self) -> AppResult<Vec<RegexScript>> {
        let conn = self.lock();
        let mut stmt = conn
            .prepare("SELECT data FROM regex_scripts ORDER BY updated_at DESC")
            .map_err(db_err)?;
        let rows = stmt.query_map([], |r| r.get::<_, String>(0)).map_err(db_err)?;
        let mut out = Vec::new();
        for row in rows {
            out.push(serde_json::from_str(&row.map_err(db_err)?).map_err(json_err)?);
        }
        Ok(out)
    }

    pub fn save_regex_script(&self, r: &RegexScript) -> AppResult<RegexScript> {
        let now = now_ms();
        let mut stored = r.clone();
        if stored.id.is_empty() {
            stored.id = rt_core::new_id("regex");
        }
        let data = serde_json::to_string(&stored).map_err(json_err)?;
        let conn = self.lock();
        conn.execute(
            r#"INSERT INTO regex_scripts(id, name, scope, data, created_at, updated_at) VALUES(?1, ?2, ?3, ?4, ?5, ?6)
               ON CONFLICT(id) DO UPDATE SET name = excluded.name, scope = excluded.scope, data = excluded.data, updated_at = excluded.updated_at"#,
            params![stored.id, stored.name, stored.scope as i64, data, now, now],
        )
        .map_err(db_err)?;
        Ok(stored)
    }

    pub fn delete_regex_script(&self, id: &str) -> AppResult<()> {
        let conn = self.lock();
        let n = conn.execute("DELETE FROM regex_scripts WHERE id = ?1", [id]).map_err(db_err)?;
        if n == 0 {
            return Err(AppError::NotFound(format!("regex {id}")));
        }
        Ok(())
    }

    // ---------- Connections ----------
    pub fn list_connections(&self) -> AppResult<Vec<ConnectionProfile>> {
        let conn = self.lock();
        let mut stmt = conn
            .prepare("SELECT data FROM connections ORDER BY updated_at DESC")
            .map_err(db_err)?;
        let rows = stmt.query_map([], |r| r.get::<_, String>(0)).map_err(db_err)?;
        let mut out = Vec::new();
        for row in rows {
            out.push(serde_json::from_str(&row.map_err(db_err)?).map_err(json_err)?);
        }
        Ok(out)
    }

    pub fn get_connection(&self, id: &str) -> AppResult<ConnectionProfile> {
        let conn = self.lock();
        let raw: Option<String> = conn
            .query_row("SELECT data FROM connections WHERE id = ?1", [id], |r| r.get(0))
            .optional()
            .map_err(db_err)?;
        match raw {
            Some(s) => serde_json::from_str(&s).map_err(json_err),
            None => Err(AppError::NotFound(format!("connection {id}"))),
        }
    }

    pub fn save_connection(&self, c: &ConnectionProfile) -> AppResult<ConnectionProfile> {
        if c.name.trim().is_empty() {
            return Err(AppError::Invalid("connection name is empty".into()));
        }
        let now = now_ms();
        let mut stored = c.clone();
        if stored.id.is_empty() {
            stored.id = rt_core::new_id("conn");
        }
        if stored.created_at == 0 {
            stored.created_at = now;
        }
        stored.updated_at = now;
        let data = serde_json::to_string(&stored).map_err(json_err)?;
        let conn = self.lock();
        conn.execute(
            r#"INSERT INTO connections(id, name, data, created_at, updated_at) VALUES(?1, ?2, ?3, ?4, ?5)
               ON CONFLICT(id) DO UPDATE SET name = excluded.name, data = excluded.data, updated_at = excluded.updated_at"#,
            params![stored.id, stored.name, data, stored.created_at, stored.updated_at],
        )
        .map_err(db_err)?;
        Ok(stored)
    }

    pub fn delete_connection(&self, id: &str) -> AppResult<()> {
        let mut conn = self.lock();
        let tx = conn.transaction().map_err(db_err)?;
        let n = tx.execute("DELETE FROM connections WHERE id = ?1", [id]).map_err(db_err)?;
        if n == 0 {
            return Err(AppError::NotFound(format!("connection {id}")));
        }

        let raw: Option<String> = tx
            .query_row("SELECT value FROM settings WHERE key = 'app'", [], |r| r.get(0))
            .optional()
            .map_err(db_err)?;
        if let Some(raw) = raw {
            if let Ok(mut settings) = serde_json::from_str::<AppSettings>(&raw) {
                if settings.active_connection_id.as_deref() == Some(id) {
                    settings.active_connection_id = None;
                    let data = serde_json::to_string(&settings).map_err(json_err)?;
                    tx.execute("UPDATE settings SET value = ?1 WHERE key = 'app'", [data])
                        .map_err(db_err)?;
                }
            }
        }
        tx.commit().map_err(db_err)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn connection_crud_clears_active_id_on_delete() {
        let store = Store::open_in_memory().unwrap();
        let mut profile = store
            .save_connection(&ConnectionProfile { name: "Test connection".into(), ..Default::default() })
            .unwrap();
        assert_eq!(store.list_connections().unwrap().len(), 1);
        assert_eq!(store.get_connection(&profile.id).unwrap().name, "Test connection");

        profile.name = "Updated connection".into();
        store.save_connection(&profile).unwrap();
        assert_eq!(store.list_connections().unwrap().len(), 1);
        assert_eq!(store.get_connection(&profile.id).unwrap().name, "Updated connection");

        let mut settings = store.get_settings().unwrap();
        settings.active_connection_id = Some(profile.id.clone());
        store.save_settings(&settings).unwrap();
        store.delete_connection(&profile.id).unwrap();

        assert!(store.list_connections().unwrap().is_empty());
        assert!(store.get_connection(&profile.id).is_err());
        assert_eq!(store.get_settings().unwrap().active_connection_id, None);
        assert!(store.delete_connection(&profile.id).is_err());
    }

    #[test]
    fn deleting_non_active_connection_preserves_active_id() {
        let store = Store::open_in_memory().unwrap();
        let active = store.save_connection(&ConnectionProfile { name: "Active".into(), ..Default::default() }).unwrap();
        let other = store.save_connection(&ConnectionProfile { name: "Other".into(), ..Default::default() }).unwrap();
        let mut settings = store.get_settings().unwrap();
        settings.active_connection_id = Some(active.id.clone());
        store.save_settings(&settings).unwrap();

        store.delete_connection(&other.id).unwrap();
        assert_eq!(store.get_settings().unwrap().active_connection_id.as_deref(), Some(active.id.as_str()));
        assert_eq!(store.list_connections().unwrap().len(), 1);
    }

    #[test]
    fn preset_raw_roundtrip_preserved() {
        let store = Store::open_in_memory().unwrap();
        let raw = serde_json::json!({"temperature": 0.7, "prompts": [{"identifier": "main", "content": "hi"}], "vendor_ext": {"keep": true}});
        let p = store
            .save_preset(&Preset {
                name: "Test".into(),
                data: raw.clone(),
                raw: raw.clone(),
                ..Default::default()
            })
            .unwrap();
        let got = store.get_preset(&p.id).unwrap();
        assert_eq!(got.raw["vendor_ext"]["keep"], true);
    }

    #[test]
    fn worldbook_entries_roundtrip() {
        let store = Store::open_in_memory().unwrap();
        let mut e = rt_core::WorldbookEntry::default();
        e.key = vec!["dragon".into()];
        e.content = "Dragons hoard gold.".into();
        let w = store
            .save_worldbook(&Worldbook { name: "Lore".into(), entries: vec![e], ..Default::default() })
            .unwrap();
        let got = store.get_worldbook(&w.id).unwrap();
        assert_eq!(got.entries[0].key[0], "dragon");
    }
}
