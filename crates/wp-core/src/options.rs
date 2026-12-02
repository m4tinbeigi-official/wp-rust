//! WordPress Options API (`wp-includes/option.php`).

use std::collections::HashMap;
use std::sync::{Arc, RwLock};

use wp_db::{SqlValue, WpDb};

use crate::CoreError;

/// In-memory cached WordPress options store (`wp_options`).
#[derive(Clone)]
pub struct OptionStore {
    db: WpDb,
    cache: Arc<RwLock<HashMap<String, String>>>,
}

impl OptionStore {
    pub fn new(db: WpDb) -> Self {
        Self {
            db,
            cache: Arc::new(RwLock::new(HashMap::new())),
        }
    }

    /// Preload all options marked `autoload = 'yes'` or `'on'` into memory.
    pub async fn preload_autoload(&self) -> Result<usize, CoreError> {
        let table = self.db.table("options")?;
        let sql = format!(
            "SELECT option_name, option_value FROM {table} WHERE autoload IN ('yes', 'on', 'auto', 'auto-on')"
        );
        let rows = self.db.query_rows(sql, vec![]).await?;
        let mut guard = self.cache.write().expect("options cache lock poisoned");
        let mut count = 0;
        for row in rows {
            if let (Some(k), Some(v)) = (row.first(), row.get(1)) {
                let key = k.clone().into_string_lossy();
                let val = v.clone().into_string_lossy();
                guard.insert(key, val);
                count += 1;
            }
        }
        Ok(count)
    }

    /// Equivalent to `get_option($option, $default)`.
    pub async fn get_option(&self, name: &str) -> Result<Option<String>, CoreError> {
        if let Some(val) = self
            .cache
            .read()
            .expect("options cache lock poisoned")
            .get(name)
            .cloned()
        {
            return Ok(Some(val));
        }

        let val = self.db.get_option(name).await?;
        if let Some(ref v) = val {
            self.cache
                .write()
                .expect("options cache lock poisoned")
                .insert(name.to_string(), v.clone());
        }
        Ok(val)
    }

    /// Equivalent to `update_option($option, $value)`.
    pub async fn update_option(&self, name: &str, value: &str) -> Result<(), CoreError> {
        let table = self.db.table("options")?;
        let existing = self.db.get_option(name).await?;
        if existing.is_some() {
            let sql = format!("UPDATE {table} SET option_value = ?1 WHERE option_name = ?2");
            self.db
                .execute(
                    sql,
                    vec![
                        SqlValue::Text(value.to_string()),
                        SqlValue::Text(name.to_string()),
                    ],
                )
                .await?;
        } else {
            let sql = format!(
                "INSERT INTO {table} (option_name, option_value, autoload) VALUES (?1, ?2, 'yes')"
            );
            self.db
                .execute(
                    sql,
                    vec![
                        SqlValue::Text(name.to_string()),
                        SqlValue::Text(value.to_string()),
                    ],
                )
                .await?;
        }

        self.cache
            .write()
            .expect("options cache lock poisoned")
            .insert(name.to_string(), value.to_string());
        Ok(())
    }

    /// Equivalent to `delete_option($option)`.
    pub async fn delete_option(&self, name: &str) -> Result<bool, CoreError> {
        let table = self.db.table("options")?;
        let sql = format!("DELETE FROM {table} WHERE option_name = ?1");
        let res = self
            .db
            .execute(sql, vec![SqlValue::Text(name.to_string())])
            .await?;
        self.cache
            .write()
            .expect("options cache lock poisoned")
            .remove(name);
        Ok(res.rows_affected > 0)
    }
}
