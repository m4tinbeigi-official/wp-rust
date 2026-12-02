//! WordPress Users API (`wp-includes/user.php` and `class-wp-user.php`).

use serde::Serialize;
use wp_db::{SqlValue, WpDb};

use crate::CoreError;

const USER_COLUMNS: &str = "ID, user_login, user_pass, user_nicename, user_email, user_url, \
    user_registered, user_status, display_name";

/// Core `WP_User` representation.
#[derive(Debug, Clone, Serialize)]
pub struct WpUser {
    pub id: i64,
    pub user_login: String,
    #[serde(skip_serializing)]
    pub user_pass: String,
    pub user_nicename: String,
    pub user_email: String,
    pub user_url: String,
    pub user_registered: String,
    pub user_status: i64,
    pub display_name: String,
}

impl WpUser {
    fn from_row(row: Vec<SqlValue>) -> Option<Self> {
        let mut it = row.into_iter();
        Some(Self {
            id: it.next()?.as_i64()?,
            user_login: it.next()?.into_string_lossy(),
            user_pass: it.next()?.into_string_lossy(),
            user_nicename: it.next()?.into_string_lossy(),
            user_email: it.next()?.into_string_lossy(),
            user_url: it.next()?.into_string_lossy(),
            user_registered: it.next()?.into_string_lossy(),
            user_status: it.next()?.as_i64().unwrap_or(0),
            display_name: it.next()?.into_string_lossy(),
        })
    }
}

/// Equivalent to `get_userdata($user_id)`.
pub async fn get_user_by_id(db: &WpDb, id: i64) -> Result<Option<WpUser>, CoreError> {
    let table = db.table("users")?;
    let sql = format!("SELECT {USER_COLUMNS} FROM {table} WHERE ID = ?1 LIMIT 1");
    let rows = db.query_rows(sql, vec![SqlValue::Int(id)]).await?;
    Ok(rows.into_iter().next().and_then(WpUser::from_row))
}

/// Equivalent to `get_user_by('login', $login)`.
pub async fn get_user_by_login(db: &WpDb, login: &str) -> Result<Option<WpUser>, CoreError> {
    let table = db.table("users")?;
    let sql = format!("SELECT {USER_COLUMNS} FROM {table} WHERE user_login = ?1 LIMIT 1");
    let rows = db
        .query_rows(sql, vec![SqlValue::Text(login.to_string())])
        .await?;
    Ok(rows.into_iter().next().and_then(WpUser::from_row))
}

/// Equivalent to `get_user_by('email', $email)`.
pub async fn get_user_by_email(db: &WpDb, email: &str) -> Result<Option<WpUser>, CoreError> {
    let table = db.table("users")?;
    let sql = format!("SELECT {USER_COLUMNS} FROM {table} WHERE user_email = ?1 LIMIT 1");
    let rows = db
        .query_rows(sql, vec![SqlValue::Text(email.to_string())])
        .await?;
    Ok(rows.into_iter().next().and_then(WpUser::from_row))
}

/// Fetch a user meta value from `wp_usermeta` (`get_user_meta($user_id, $key, true)`).
pub async fn get_user_meta(
    db: &WpDb,
    user_id: i64,
    key: &str,
) -> Result<Option<String>, CoreError> {
    let table = db.table("usermeta")?;
    let sql = format!(
        "SELECT meta_value FROM {table} WHERE user_id = ?1 AND meta_key = ?2 LIMIT 1"
    );
    let rows = db
        .query_rows(
            sql,
            vec![SqlValue::Int(user_id), SqlValue::Text(key.to_string())],
        )
        .await?;
    Ok(rows
        .into_iter()
        .next()
        .and_then(|mut r| r.pop().map(SqlValue::into_string_lossy)))
}
