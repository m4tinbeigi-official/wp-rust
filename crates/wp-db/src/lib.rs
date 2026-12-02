//! WordPress database abstraction layer (equivalent to `wp-includes/class-wpdb.php`).

pub mod schema;

use std::ffi::{CStr, CString};
use std::path::PathBuf;
use std::ptr;

use libsqlite3_sys::{
    sqlite3, sqlite3_bind_int64, sqlite3_bind_null, sqlite3_bind_text, sqlite3_changes,
    sqlite3_close, sqlite3_column_count, sqlite3_column_int64, sqlite3_column_text,
    sqlite3_column_type, sqlite3_errmsg, sqlite3_finalize, sqlite3_last_insert_rowid,
    sqlite3_open_v2, sqlite3_prepare_v2, sqlite3_step, SQLITE_DONE, SQLITE_INTEGER, SQLITE_NULL,
    SQLITE_OK, SQLITE_OPEN_CREATE, SQLITE_OPEN_READWRITE, SQLITE_ROW, SQLITE_TRANSIENT,
};
use thiserror::Error;
use wp_config::{DatabaseBackend, WpConfig};

/// Errors returned by database operations.
#[derive(Debug, Error)]
pub enum DbError {
    #[error("database backend is not yet supported: {0}")]
    UnsupportedBackend(String),
    #[error("invalid table name: {0}")]
    InvalidTableName(String),
    #[error("invalid database path or query string: {0}")]
    InvalidString(#[from] std::ffi::NulError),
    #[error("sqlite error ({code}): {message}")]
    Sqlite { code: i32, message: String },
    #[error("blocking task failed: {0}")]
    Join(#[from] tokio::task::JoinError),
}

/// Typed SQL parameter / column value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SqlValue {
    Null,
    Int(i64),
    Text(String),
}

impl SqlValue {
    pub fn as_str(&self) -> Option<&str> {
        match self {
            SqlValue::Text(s) => Some(s.as_str()),
            _ => None,
        }
    }

    pub fn as_i64(&self) -> Option<i64> {
        match self {
            SqlValue::Int(i) => Some(*i),
            SqlValue::Text(s) => s.parse().ok(),
            _ => None,
        }
    }

    pub fn into_string_lossy(self) -> String {
        match self {
            SqlValue::Null => String::new(),
            SqlValue::Int(i) => i.to_string(),
            SqlValue::Text(s) => s,
        }
    }
}

/// Result of an `INSERT` / `UPDATE` / `DELETE` statement.
#[derive(Debug, Clone, Copy)]
pub struct ExecResult {
    pub rows_affected: i32,
    pub last_insert_id: i64,
}

struct SqliteConn {
    raw: *mut sqlite3,
}

impl Drop for SqliteConn {
    fn drop(&mut self) {
        if !self.raw.is_null() {
            unsafe {
                sqlite3_close(self.raw);
            }
        }
    }
}

struct StmtGuard(*mut libsqlite3_sys::sqlite3_stmt);

impl Drop for StmtGuard {
    fn drop(&mut self) {
        unsafe {
            sqlite3_finalize(self.0);
        }
    }
}

impl SqliteConn {
    fn open_read_write(path: &std::path::Path) -> Result<Self, DbError> {
        Self::open_with_flags(path, SQLITE_OPEN_READWRITE)
    }

    fn open_create(path: &std::path::Path) -> Result<Self, DbError> {
        Self::open_with_flags(path, SQLITE_OPEN_READWRITE | SQLITE_OPEN_CREATE)
    }

    fn open_with_flags(path: &std::path::Path, flags: i32) -> Result<Self, DbError> {
        let c_path = CString::new(path.to_string_lossy().as_bytes())?;
        let mut raw: *mut sqlite3 = ptr::null_mut();
        let rc = unsafe { sqlite3_open_v2(c_path.as_ptr(), &mut raw, flags, ptr::null()) };
        if rc != SQLITE_OK {
            let msg = if raw.is_null() {
                "unable to open sqlite database".to_string()
            } else {
                let err = unsafe { CStr::from_ptr(sqlite3_errmsg(raw)) }
                    .to_string_lossy()
                    .into_owned();
                unsafe { sqlite3_close(raw) };
                err
            };
            return Err(DbError::Sqlite {
                code: rc,
                message: msg,
            });
        }
        Ok(Self { raw })
    }

    fn last_error(&self, code: i32) -> DbError {
        let message = unsafe { CStr::from_ptr(sqlite3_errmsg(self.raw)) }
            .to_string_lossy()
            .into_owned();
        DbError::Sqlite { code, message }
    }

    fn prepare_and_bind(
        &self,
        sql: &str,
        params: &[SqlValue],
    ) -> Result<StmtGuard, DbError> {
        let c_sql = CString::new(sql)?;
        let mut stmt = ptr::null_mut();
        let rc = unsafe {
            sqlite3_prepare_v2(self.raw, c_sql.as_ptr(), -1, &mut stmt, ptr::null_mut())
        };
        if rc != SQLITE_OK {
            return Err(self.last_error(rc));
        }
        let guard = StmtGuard(stmt);

        for (idx, param) in params.iter().enumerate() {
            let pos = (idx + 1) as i32;
            let rc = match param {
                SqlValue::Null => unsafe { sqlite3_bind_null(stmt, pos) },
                SqlValue::Int(v) => unsafe { sqlite3_bind_int64(stmt, pos, *v) },
                SqlValue::Text(s) => {
                    let c_val = CString::new(s.as_str())?;
                    unsafe {
                        sqlite3_bind_text(stmt, pos, c_val.as_ptr(), -1, SQLITE_TRANSIENT())
                    }
                }
            };
            if rc != SQLITE_OK {
                return Err(self.last_error(rc));
            }
        }

        Ok(guard)
    }

    fn query_rows(&self, sql: &str, params: &[SqlValue]) -> Result<Vec<Vec<SqlValue>>, DbError> {
        let guard = self.prepare_and_bind(sql, params)?;
        let col_count = unsafe { sqlite3_column_count(guard.0) };
        let mut rows = Vec::new();

        loop {
            let step = unsafe { sqlite3_step(guard.0) };
            if step == SQLITE_ROW {
                let mut row = Vec::with_capacity(col_count as usize);
                for col in 0..col_count {
                    let col_type = unsafe { sqlite3_column_type(guard.0, col) };
                    let val = match col_type {
                        SQLITE_NULL => SqlValue::Null,
                        SQLITE_INTEGER => {
                            SqlValue::Int(unsafe { sqlite3_column_int64(guard.0, col) })
                        }
                        _ => {
                            let txt = unsafe { sqlite3_column_text(guard.0, col) };
                            if txt.is_null() {
                                SqlValue::Null
                            } else {
                                let s = unsafe {
                                    CStr::from_ptr(txt as *const std::os::raw::c_char)
                                }
                                .to_string_lossy()
                                .into_owned();
                                SqlValue::Text(s)
                            }
                        }
                    };
                    row.push(val);
                }
                rows.push(row);
            } else if step == SQLITE_DONE {
                break;
            } else {
                return Err(self.last_error(step));
            }
        }

        Ok(rows)
    }

    fn execute(&self, sql: &str, params: &[SqlValue]) -> Result<ExecResult, DbError> {
        let guard = self.prepare_and_bind(sql, params)?;
        let step = unsafe { sqlite3_step(guard.0) };
        if step != SQLITE_DONE && step != SQLITE_ROW {
            return Err(self.last_error(step));
        }
        let rows_affected = unsafe { sqlite3_changes(self.raw) };
        let last_insert_id = unsafe { sqlite3_last_insert_rowid(self.raw) };
        Ok(ExecResult {
            rows_affected,
            last_insert_id,
        })
    }
}

/// WordPress database handle (`wpdb` equivalent).
#[derive(Debug, Clone)]
pub struct WpDb {
    db_path: PathBuf,
    prefix: String,
}

impl WpDb {
    /// Validate configuration and verify connectivity to the WordPress database.
    pub async fn connect(config: &WpConfig) -> Result<Self, DbError> {
        let db_path = match &config.database {
            DatabaseBackend::Sqlite { path } => path.clone(),
            DatabaseBackend::Mysql { .. } => {
                return Err(DbError::UnsupportedBackend(
                    "MySQL backend will be added in a future step; SQLite is active".to_string(),
                ));
            }
        };

        let db = Self {
            db_path,
            prefix: config.table_prefix.clone(),
        };
        db.health_check().await?;
        Ok(db)
    }

    /// Create or open a SQLite database at `db_path` (used by installer & integration tests).
    pub async fn create_sqlite(db_path: PathBuf, prefix: String) -> Result<Self, DbError> {
        let path_clone = db_path.clone();
        tokio::task::spawn_blocking(move || {
            let _ = SqliteConn::open_create(&path_clone)?;
            Ok::<_, DbError>(())
        })
        .await??;

        let db = Self { db_path, prefix };
        db.health_check().await?;
        Ok(db)
    }

    /// Return the configured table prefix.
    pub fn prefix(&self) -> &str {
        &self.prefix
    }

    /// Return the prefixed table name after validating identifier characters.
    pub fn table(&self, name: &str) -> Result<String, DbError> {
        if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
            return Err(DbError::InvalidTableName(name.to_string()));
        }
        Ok(format!("{}{}", self.prefix, name))
    }

    /// Execute a parameterized `SELECT` query and return rows of `SqlValue`.
    pub async fn query_rows(
        &self,
        sql: String,
        params: Vec<SqlValue>,
    ) -> Result<Vec<Vec<SqlValue>>, DbError> {
        let path = self.db_path.clone();
        tokio::task::spawn_blocking(move || {
            let conn = SqliteConn::open_read_write(&path)?;
            conn.query_rows(&sql, &params)
        })
        .await?
    }

    /// Execute a parameterized `INSERT`, `UPDATE`, or `DELETE` query.
    pub async fn execute(&self, sql: String, params: Vec<SqlValue>) -> Result<ExecResult, DbError> {
        let path = self.db_path.clone();
        tokio::task::spawn_blocking(move || {
            let conn = SqliteConn::open_read_write(&path)?;
            conn.execute(&sql, &params)
        })
        .await?
    }

    /// Run a lightweight connectivity check.
    pub async fn health_check(&self) -> Result<(), DbError> {
        let _ = self.query_rows("SELECT 1".to_string(), vec![]).await?;
        Ok(())
    }

    /// Fetch a single option value from `wp_options`.
    pub async fn get_option(&self, option_name: &str) -> Result<Option<String>, DbError> {
        let table = self.table("options")?;
        let sql = format!("SELECT option_value FROM {table} WHERE option_name = ?1 LIMIT 1");
        let rows = self
            .query_rows(sql, vec![SqlValue::Text(option_name.to_string())])
            .await?;
        Ok(rows
            .into_iter()
            .next()
            .and_then(|mut r| r.pop())
            .and_then(|v| match v {
                SqlValue::Null => None,
                other => Some(other.into_string_lossy()),
            }))
    }

    /// Count published posts in `wp_posts`.
    pub async fn published_post_count(&self) -> Result<i64, DbError> {
        let table = self.table("posts")?;
        let sql = format!(
            "SELECT COUNT(*) AS cnt FROM {table} WHERE post_status = 'publish' AND post_type = 'post'"
        );
        let rows = self.query_rows(sql, vec![]).await?;
        Ok(rows
            .into_iter()
            .next()
            .and_then(|r| r.into_iter().next())
            .and_then(|v| v.as_i64())
            .unwrap_or(0))
    }
}
