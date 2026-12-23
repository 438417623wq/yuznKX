use crate::{db_err, json_err, Store};
use rt_core::{now_ms, AppResult, AppSettings, GlobalVariable, ScopedVariable};
use rusqlite::{params, OptionalExtension};
use serde_json::Value;

impl Store {
    pub fn get_settings(&self) -> AppResult<AppSettings> {
        let conn = self.lock();
        let raw: Option<String> = conn
            .query_row("SELECT value FROM settings WHERE key = 'app'", [], |r| r.get(0))
            .optional()
            .map_err(db_err)?;
        match raw {
            Some(s) => Ok(serde_json::from_str(&s).unwrap_or_else(|_| AppSettings::defaults())),
            None => Ok(AppSettings::defaults()),
        }
    }

    pub fn save_settings(&self, s: &AppSettings) -> AppResult<AppSettings> {
        let data = serde_json::to_string(s).map_err(json_err)?;
        let conn = self.lock();
        conn.execute(
            "INSERT INTO settings(key, value) VALUES('app', ?1) ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            [data],
        )
        .map_err(db_err)?;
        Ok(s.clone())
    }

    // ---------- Global variables ----------
    pub fn get_global_variable(&self, key: &str) -> AppResult<Option<Value>> {
        let conn = self.lock();
        let raw: Option<String> = conn
            .query_row("SELECT value FROM global_variables WHERE key = ?1", [key], |r| r.get(0))
            .optional()
            .map_err(db_err)?;
        Ok(raw.and_then(|s| serde_json::from_str(&s).ok()))
    }

    pub fn get_global_variables(&self) -> AppResult<Vec<GlobalVariable>> {
        let conn = self.lock();
        let mut stmt = conn
            .prepare("SELECT key, value, updated_at FROM global_variables ORDER BY key ASC")
            .map_err(db_err)?;
        let rows = stmt
            .query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, i64>(2)?,
                ))
            })
            .map_err(db_err)?;
        let mut out = Vec::new();
        for row in rows {
            let (key, value, updated_at) = row.map_err(db_err)?;
            out.push(GlobalVariable {
                key,
                value: serde_json::from_str(&value).unwrap_or(Value::Null),
                updated_at,
            });
        }
        Ok(out)
    }

    pub fn set_global_variable(&self, key: &str, value: &Value) -> AppResult<()> {
        let conn = self.lock();
        conn.execute(
            "INSERT INTO global_variables(key, value, updated_at) VALUES(?1, ?2, ?3)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at",
            params![key, serde_json::to_string(value).map_err(json_err)?, now_ms()],
        )
        .map_err(db_err)?;
        Ok(())
    }

    pub fn delete_global_variable(&self, key: &str) -> AppResult<()> {
        let conn = self.lock();
        conn.execute("DELETE FROM global_variables WHERE key = ?1", [key])
            .map_err(db_err)?;
        Ok(())
    }

    // ---------- Scoped variables ----------
    // scope: character | chat | floor | branch | swipe
    pub fn get_scoped_variables(&self, scope: &str, owner_id: &str) -> AppResult<Vec<ScopedVariable>> {
        let conn = self.lock();
        let mut stmt = conn
            .prepare("SELECT scope, owner_id, key, value, updated_at FROM scoped_variables WHERE scope = ?1 AND owner_id = ?2 ORDER BY key ASC")
            .map_err(db_err)?;
        let rows = stmt
            .query_map(params![scope, owner_id], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, i64>(4)?,
                ))
            })
            .map_err(db_err)?;
        let mut out = Vec::new();
        for row in rows {
            let (scope, owner_id, key, value, updated_at) = row.map_err(db_err)?;
            out.push(ScopedVariable {
                scope,
                owner_id,
                key,
                value: serde_json::from_str(&value).unwrap_or(Value::Null),
                updated_at,
            });
        }
        Ok(out)
    }

    pub fn get_scoped_variable(&self, scope: &str, owner_id: &str, key: &str) -> AppResult<Option<Value>> {
        let conn = self.lock();
        let raw: Option<String> = conn
            .query_row(
                "SELECT value FROM scoped_variables WHERE scope = ?1 AND owner_id = ?2 AND key = ?3",
                params![scope, owner_id, key],
                |r| r.get(0),
            )
            .optional()
            .map_err(db_err)?;
        Ok(raw.and_then(|s| serde_json::from_str(&s).ok()))
    }

    pub fn set_scoped_variable(&self, scope: &str, owner_id: &str, key: &str, value: &Value) -> AppResult<()> {
        let conn = self.lock();
        conn.execute(
            "INSERT INTO scoped_variables(scope, owner_id, key, value, updated_at) VALUES(?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(scope, owner_id, key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at",
            params![scope, owner_id, key, serde_json::to_string(value).map_err(json_err)?, now_ms()],
        )
        .map_err(db_err)?;
        Ok(())
    }

    pub fn delete_scoped_variable(&self, scope: &str, owner_id: &str, key: &str) -> AppResult<()> {
        let conn = self.lock();
        conn.execute(
            "DELETE FROM scoped_variables WHERE scope = ?1 AND owner_id = ?2 AND key = ?3",
            params![scope, owner_id, key],
        )
        .map_err(db_err)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn global_and_scoped_variables_are_isolated() {
        let store = Store::open_in_memory().unwrap();
        store.set_global_variable("player", &json!("A")).unwrap();
        store.set_scoped_variable("chat", "s1", "hp", &json!(5)).unwrap();
        store.set_scoped_variable("chat", "s2", "hp", &json!(9)).unwrap();
        assert_eq!(store.get_global_variable("player").unwrap().unwrap(), json!("A"));
        assert_eq!(store.get_scoped_variable("chat", "s1", "hp").unwrap().unwrap(), json!(5));
        assert_eq!(store.get_scoped_variable("chat", "s2", "hp").unwrap().unwrap(), json!(9));
        store.delete_scoped_variable("chat", "s1", "hp").unwrap();
        assert!(store.get_scoped_variable("chat", "s1", "hp").unwrap().is_none());
    }

    #[test]
    fn settings_default_theme_is_dark() {
        let store = Store::open_in_memory().unwrap();
        let s = store.get_settings().unwrap();
        assert_eq!(s.theme, "dark");
    }
}
