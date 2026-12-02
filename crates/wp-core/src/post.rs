//! WordPress Post API (`wp-includes/post.php` and `class-wp-post.php`).

use serde::Serialize;
use wp_db::{SqlValue, WpDb};

use crate::CoreError;

pub const POST_COLUMNS: &str = "ID, post_author, post_date, post_date_gmt, post_content, \
    post_title, post_excerpt, post_status, comment_status, ping_status, post_name, \
    post_modified, post_modified_gmt, post_parent, guid, menu_order, post_type, \
    post_mime_type, comment_count";

/// Core `WP_Post` representation.
#[derive(Debug, Clone, Serialize)]
pub struct WpPost {
    pub id: i64,
    pub post_author: i64,
    pub post_date: String,
    pub post_date_gmt: String,
    pub post_content: String,
    pub post_title: String,
    pub post_excerpt: String,
    pub post_status: String,
    pub comment_status: String,
    pub ping_status: String,
    pub post_name: String,
    pub post_modified: String,
    pub post_modified_gmt: String,
    pub post_parent: i64,
    pub guid: String,
    pub menu_order: i64,
    pub post_type: String,
    pub post_mime_type: String,
    pub comment_count: i64,
}

impl WpPost {
    pub(crate) fn from_row(row: Vec<SqlValue>) -> Option<Self> {
        let mut it = row.into_iter();
        Some(Self {
            id: it.next()?.as_i64()?,
            post_author: it.next()?.as_i64().unwrap_or(0),
            post_date: it.next()?.into_string_lossy(),
            post_date_gmt: it.next()?.into_string_lossy(),
            post_content: it.next()?.into_string_lossy(),
            post_title: it.next()?.into_string_lossy(),
            post_excerpt: it.next()?.into_string_lossy(),
            post_status: it.next()?.into_string_lossy(),
            comment_status: it.next()?.into_string_lossy(),
            ping_status: it.next()?.into_string_lossy(),
            post_name: it.next()?.into_string_lossy(),
            post_modified: it.next()?.into_string_lossy(),
            post_modified_gmt: it.next()?.into_string_lossy(),
            post_parent: it.next()?.as_i64().unwrap_or(0),
            guid: it.next()?.into_string_lossy(),
            menu_order: it.next()?.as_i64().unwrap_or(0),
            post_type: it.next()?.into_string_lossy(),
            post_mime_type: it.next()?.into_string_lossy(),
            comment_count: it.next()?.as_i64().unwrap_or(0),
        })
    }
}

/// Input for creating or updating a post (`wp_insert_post`).
#[derive(Debug, Clone)]
pub struct NewPost {
    pub post_author: i64,
    pub post_title: String,
    pub post_content: String,
    pub post_excerpt: String,
    pub post_status: String,
    pub post_type: String,
    pub post_name: String,
    pub post_parent: i64,
}

/// Equivalent to `get_post($id)`.
pub async fn get_post(db: &WpDb, id: i64) -> Result<Option<WpPost>, CoreError> {
    let table = db.table("posts")?;
    let sql = format!("SELECT {POST_COLUMNS} FROM {table} WHERE ID = ?1 LIMIT 1");
    let rows = db.query_rows(sql, vec![SqlValue::Int(id)]).await?;
    Ok(rows.into_iter().next().and_then(WpPost::from_row))
}

/// Fetch a post by slug (`post_name`) and `post_type`.
pub async fn get_post_by_name(
    db: &WpDb,
    slug: &str,
    post_type: &str,
) -> Result<Option<WpPost>, CoreError> {
    let table = db.table("posts")?;
    let sql = format!(
        "SELECT {POST_COLUMNS} FROM {table} \
         WHERE post_name = ?1 AND post_type = ?2 AND post_status = 'publish' LIMIT 1"
    );
    let rows = db
        .query_rows(
            sql,
            vec![
                SqlValue::Text(slug.to_string()),
                SqlValue::Text(post_type.to_string()),
            ],
        )
        .await?;
    Ok(rows.into_iter().next().and_then(WpPost::from_row))
}

/// Equivalent to `wp_insert_post(...)` for creating a new post.
pub async fn insert_post(db: &WpDb, input: NewPost) -> Result<i64, CoreError> {
    let table = db.table("posts")?;
    let sql = format!(
        "INSERT INTO {table} \
         (post_author, post_date, post_date_gmt, post_content, post_title, post_excerpt, \
          post_status, comment_status, ping_status, post_password, post_name, to_ping, pinged, \
          post_modified, post_modified_gmt, post_content_filtered, post_parent, guid, menu_order, \
          post_type, post_mime_type, comment_count) \
         VALUES (?1, datetime('now'), datetime('now'), ?2, ?3, ?4, ?5, 'open', 'open', '', ?6, '', '', \
                 datetime('now'), datetime('now'), '', ?7, '', 0, ?8, '', 0)"
    );
    let res = db
        .execute(
            sql,
            vec![
                SqlValue::Int(input.post_author),
                SqlValue::Text(input.post_content),
                SqlValue::Text(input.post_title),
                SqlValue::Text(input.post_excerpt),
                SqlValue::Text(input.post_status),
                SqlValue::Text(input.post_name),
                SqlValue::Int(input.post_parent),
                SqlValue::Text(input.post_type),
            ],
        )
        .await?;
    Ok(res.last_insert_id)
}

/// Update an existing post (`wp_update_post`).
pub async fn update_post(
    db: &WpDb,
    id: i64,
    title: &str,
    content: &str,
    status: &str,
) -> Result<bool, CoreError> {
    let table = db.table("posts")?;
    let sql = format!(
        "UPDATE {table} SET post_title = ?1, post_content = ?2, post_status = ?3, \
         post_modified = datetime('now'), post_modified_gmt = datetime('now') WHERE ID = ?4"
    );
    let res = db
        .execute(
            sql,
            vec![
                SqlValue::Text(title.to_string()),
                SqlValue::Text(content.to_string()),
                SqlValue::Text(status.to_string()),
                SqlValue::Int(id),
            ],
        )
        .await?;
    Ok(res.rows_affected > 0)
}

/// Delete a post by ID (`wp_delete_post($id, true)`).
pub async fn delete_post(db: &WpDb, id: i64) -> Result<bool, CoreError> {
    let table = db.table("posts")?;
    let sql = format!("DELETE FROM {table} WHERE ID = ?1");
    let res = db.execute(sql, vec![SqlValue::Int(id)]).await?;
    Ok(res.rows_affected > 0)
}
