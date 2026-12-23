use crate::{db_err, json_err, Store};
use rt_core::{now_ms, AppError, AppResult, Character};
use rusqlite::{params, OptionalExtension};

impl Store {
    pub fn list_characters(&self) -> AppResult<Vec<Character>> {
        let conn = self.lock();
        let mut stmt = conn
            .prepare("SELECT data FROM characters ORDER BY updated_at DESC")
            .map_err(db_err)?;
        let rows = stmt
            .query_map([], |r| r.get::<_, String>(0))
            .map_err(db_err)?;
        let mut out = Vec::new();
        for row in rows {
            let raw = row.map_err(db_err)?;
            out.push(serde_json::from_str::<Character>(&raw).map_err(json_err)?);
        }
        Ok(out)
    }

    pub fn get_character(&self, id: &str) -> AppResult<Character> {
        let conn = self.lock();
        let raw: Option<String> = conn
            .query_row("SELECT data FROM characters WHERE id = ?1", [id], |r| r.get(0))
            .optional()
            .map_err(db_err)?;
        match raw {
            Some(s) => serde_json::from_str(&s).map_err(json_err),
            None => Err(AppError::NotFound(format!("character {id}"))),
        }
    }

    pub fn save_character(&self, c: &Character) -> AppResult<Character> {
        if c.name.trim().is_empty() {
            return Err(AppError::Invalid("character name is empty".into()));
        }
        let now = now_ms();
        let mut stored = c.clone();
        if stored.id.is_empty() {
            stored.id = rt_core::new_id("char");
        }
        if stored.created_at == 0 {
            stored.created_at = now;
        }
        stored.updated_at = now;
        let data = serde_json::to_string(&stored).map_err(json_err)?;
        let conn = self.lock();
        conn.execute(
            r#"INSERT INTO characters(id, name, data, created_at, updated_at)
               VALUES(?1, ?2, ?3, ?4, ?5)
               ON CONFLICT(id) DO UPDATE SET name = excluded.name, data = excluded.data, updated_at = excluded.updated_at"#,
            params![stored.id, stored.name, data, stored.created_at, stored.updated_at],
        )
        .map_err(db_err)?;
        Ok(stored)
    }

    pub fn delete_character(&self, id: &str) -> AppResult<()> {
        let conn = self.lock();
        let changed = conn
            .execute("DELETE FROM characters WHERE id = ?1", [id])
            .map_err(db_err)?;
        if changed == 0 {
            return Err(AppError::NotFound(format!("character {id}")));
        }
        conn.execute("DELETE FROM scoped_variables WHERE scope = 'character' AND owner_id = ?1", [id])
            .map_err(db_err)?;
        Ok(())
    }

    pub fn search_characters(&self, query: &str) -> AppResult<Vec<Character>> {
        let all = self.list_characters()?;
        let q = query.trim().to_lowercase();
        if q.is_empty() {
            return Ok(all);
        }
        Ok(all
            .into_iter()
            .filter(|c| {
                c.name.to_lowercase().contains(&q)
                    || c.tags.iter().any(|t| t.to_lowercase().contains(&q))
                    || c.creator.to_lowercase().contains(&q)
                    || c.description.to_lowercase().contains(&q)
            })
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn character_roundtrip_preserves_unknown_fields() {
        let store = Store::open_in_memory().unwrap();
        let mut c = Character {
            name: "Nova".into(),
            description: "A cartographer".into(),
            ..Default::default()
        };
        c.unknown_fields.insert("custom_vendor".into(), serde_json::json!({"x": 1}));
        let saved = store.save_character(&c).unwrap();
        let loaded = store.get_character(&saved.id).unwrap();
        assert_eq!(loaded.name, "Nova");
        assert_eq!(loaded.unknown_fields["custom_vendor"]["x"], 1);
        assert!(loaded.created_at > 0);
    }

    #[test]
    fn delete_character_reports_missing() {
        let store = Store::open_in_memory().unwrap();
        assert!(store.delete_character("nope").is_err());
    }
}
