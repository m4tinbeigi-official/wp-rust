//! WordPress Comments API (`wp-includes/comment.php` and `wp-comments-post.php`).

use serde::Serialize;
use wp_db::{SqlValue, WpDb};

use crate::CoreError;

const COMMENT_COLUMNS: &str = "comment_ID, comment_post_ID, comment_author, \
    comment_author_email, comment_author_url, comment_date, comment_date_gmt, \
    comment_content, comment_approved, comment_parent, user_id";

/// Core `WP_Comment` representation.
#[derive(Debug, Clone, Serialize)]
pub struct WpComment {
    pub comment_id: i64,
    pub comment_post_id: i64,
    pub comment_author: String,
    pub comment_author_email: String,
    pub comment_author_url: String,
    pub comment_date: String,
    pub comment_date_gmt: String,
    pub comment_content: String,
    pub comment_approved: String,
    pub comment_parent: i64,
    pub user_id: i64,
}

impl WpComment {
    fn from_row(row: Vec<SqlValue>) -> Option<Self> {
        let mut it = row.into_iter();
        Some(Self {
            comment_id: it.next()?.as_i64()?,
            comment_post_id: it.next()?.as_i64().unwrap_or(0),
            comment_author: it.next()?.into_string_lossy(),
            comment_author_email: it.next()?.into_string_lossy(),
            comment_author_url: it.next()?.into_string_lossy(),
            comment_date: it.next()?.into_string_lossy(),
            comment_date_gmt: it.next()?.into_string_lossy(),
            comment_content: it.next()?.into_string_lossy(),
            comment_approved: it.next()?.into_string_lossy(),
            comment_parent: it.next()?.as_i64().unwrap_or(0),
            user_id: it.next()?.as_i64().unwrap_or(0),
        })
    }
}

/// Input for inserting a new comment (`wp_insert_comment`).
#[derive(Debug, Clone)]
pub struct NewComment {
    pub post_id: i64,
    pub author: String,
    pub author_email: String,
    pub author_url: String,
    pub content: String,
    pub approved: bool,
    pub parent: i64,
    pub user_id: i64,
}

/// Fetch comments for a post (`get_comments`).
pub async fn get_comments(
    db: &WpDb,
    post_id: Option<i64>,
    approved_only: bool,
) -> Result<Vec<WpComment>, CoreError> {
    let table = db.table("comments")?;
    let mut clauses = Vec::new();
    let mut params = Vec::new();

    if let Some(pid) = post_id {
        params.push(SqlValue::Int(pid));
        clauses.push(format!("comment_post_ID = ?{}", params.len()));
    }
    if approved_only {
        clauses.push("comment_approved = '1'".to_string());
    }

    let where_sql = if clauses.is_empty() {
        String::new()
    } else {
        format!("WHERE {}", clauses.join(" AND "))
    };

    let sql = format!(
        "SELECT {COMMENT_COLUMNS} FROM {table} {where_sql} ORDER BY comment_date_gmt ASC"
    );
    let rows = db.query_rows(sql, params).await?;
    Ok(rows.into_iter().filter_map(WpComment::from_row).collect())
}

/// Insert a new comment (`wp_insert_comment`) and update `comment_count` if approved.
pub async fn insert_comment(db: &WpDb, input: NewComment) -> Result<i64, CoreError> {
    let comments_table = db.table("comments")?;
    let approved_str = if input.approved { "1" } else { "0" };

    let sql = format!(
        "INSERT INTO {comments_table} \
         (comment_post_ID, comment_author, comment_author_email, comment_author_url, \
          comment_author_IP, comment_date, comment_date_gmt, comment_content, comment_karma, \
          comment_approved, comment_agent, comment_type, comment_parent, user_id) \
         VALUES (?1, ?2, ?3, ?4, '', datetime('now'), datetime('now'), ?5, 0, ?6, 'wp-rust', 'comment', ?7, ?8)"
    );
    let res = db
        .execute(
            sql,
            vec![
                SqlValue::Int(input.post_id),
                SqlValue::Text(input.author),
                SqlValue::Text(input.author_email),
                SqlValue::Text(input.author_url),
                SqlValue::Text(input.content),
                SqlValue::Text(approved_str.to_string()),
                SqlValue::Int(input.parent),
                SqlValue::Int(input.user_id),
            ],
        )
        .await?;

    if input.approved {
        let posts_table = db.table("posts")?;
        let update_sql = format!(
            "UPDATE {posts_table} SET comment_count = comment_count + 1 WHERE ID = ?1"
        );
        db.execute(update_sql, vec![SqlValue::Int(input.post_id)])
            .await?;
    }

    Ok(res.last_insert_id)
}

/// Update comment approval status (`wp_set_comment_status`: `'1'`, `'0'`, `'spam'`, `'trash'`).
pub async fn set_comment_status(
    db: &WpDb,
    comment_id: i64,
    status: &str,
) -> Result<bool, CoreError> {
    let table = db.table("comments")?;
    let sql = format!("UPDATE {table} SET comment_approved = ?1 WHERE comment_ID = ?2");
    let res = db
        .execute(
            sql,
            vec![
                SqlValue::Text(status.to_string()),
                SqlValue::Int(comment_id),
            ],
        )
        .await?;
    Ok(res.rows_affected > 0)
}

/// Delete a comment (`wp_delete_comment`).
pub async fn delete_comment(db: &WpDb, comment_id: i64) -> Result<bool, CoreError> {
    let table = db.table("comments")?;
    let sql = format!("DELETE FROM {table} WHERE comment_ID = ?1");
    let res = db.execute(sql, vec![SqlValue::Int(comment_id)]).await?;
    Ok(res.rows_affected > 0)
}
