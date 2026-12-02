//! WordPress Media & Attachments API (`wp-includes/media.php`).

use std::path::Path;

use wp_db::{SqlValue, WpDb};

use crate::meta::update_post_meta;
use crate::post::{WpPost, POST_COLUMNS};
use crate::CoreError;

/// Save an uploaded file into `wp-content/uploads/` and insert an `attachment` post.
pub async fn insert_attachment(
    db: &WpDb,
    wp_root: &Path,
    author_id: i64,
    filename: &str,
    mime_type: &str,
    bytes: &[u8],
) -> Result<(i64, String), CoreError> {
    let safe_name: String = filename
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .collect();
    let safe_name = if safe_name.is_empty() {
        "upload.bin".to_string()
    } else {
        safe_name
    };

    let rel_path = format!("wp-rust/{safe_name}");
    let target_dir = wp_root.join("wp-content/uploads/wp-rust");
    tokio::fs::create_dir_all(&target_dir)
        .await
        .map_err(|e| CoreError::InvalidArgument(format!("failed to create uploads dir: {e}")))?;

    let full_path = target_dir.join(&safe_name);
    tokio::fs::write(&full_path, bytes)
        .await
        .map_err(|e| CoreError::InvalidArgument(format!("failed to write upload file: {e}")))?;

    let table = db.table("posts")?;
    let guid = format!("/wp-content/uploads/{rel_path}");
    let sql = format!(
        "INSERT INTO {table} \
         (post_author, post_date, post_date_gmt, post_content, post_title, post_excerpt, \
          post_status, comment_status, ping_status, post_password, post_name, to_ping, pinged, \
          post_modified, post_modified_gmt, post_content_filtered, post_parent, guid, menu_order, \
          post_type, post_mime_type, comment_count) \
         VALUES (?1, datetime('now'), datetime('now'), '', ?2, '', 'inherit', 'open', 'closed', '', \
                 ?2, '', '', datetime('now'), datetime('now'), '', 0, ?3, 0, 'attachment', ?4, 0)"
    );
    let res = db
        .execute(
            sql,
            vec![
                SqlValue::Int(author_id),
                SqlValue::Text(safe_name),
                SqlValue::Text(guid.clone()),
                SqlValue::Text(mime_type.to_string()),
            ],
        )
        .await?;

    update_post_meta(db, res.last_insert_id, "_wp_attached_file", &rel_path).await?;
    Ok((res.last_insert_id, guid))
}

/// List media attachments (`post_type = 'attachment'`).
pub async fn list_attachments(db: &WpDb, limit: i64) -> Result<Vec<WpPost>, CoreError> {
    let table = db.table("posts")?;
    let sql = format!(
        "SELECT {POST_COLUMNS} FROM {table} WHERE post_type = 'attachment' ORDER BY ID DESC LIMIT ?1"
    );
    let rows = db.query_rows(sql, vec![SqlValue::Int(limit.clamp(1, 100))]).await?;
    Ok(rows.into_iter().filter_map(WpPost::from_row).collect())
}
