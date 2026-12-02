//! WordPress Post Revisions (`wp-includes/revision.php`).

use wp_db::{SqlValue, WpDb};

use crate::post::{WpPost, POST_COLUMNS};
use crate::CoreError;

/// Save a revision snapshot for a post (`wp_save_post_revision`).
pub async fn save_post_revision(db: &WpDb, post: &WpPost) -> Result<i64, CoreError> {
    let table = db.table("posts")?;
    let rev_name = format!("{}-revision-v1", post.id);
    let sql = format!(
        "INSERT INTO {table} \
         (post_author, post_date, post_date_gmt, post_content, post_title, post_excerpt, \
          post_status, comment_status, ping_status, post_password, post_name, to_ping, pinged, \
          post_modified, post_modified_gmt, post_content_filtered, post_parent, guid, menu_order, \
          post_type, post_mime_type, comment_count) \
         VALUES (?1, datetime('now'), datetime('now'), ?2, ?3, ?4, 'inherit', 'closed', 'closed', '', \
                 ?5, '', '', datetime('now'), datetime('now'), '', ?6, '', 0, 'revision', '', 0)"
    );
    let res = db
        .execute(
            sql,
            vec![
                SqlValue::Int(post.post_author),
                SqlValue::Text(post.post_content.clone()),
                SqlValue::Text(post.post_title.clone()),
                SqlValue::Text(post.post_excerpt.clone()),
                SqlValue::Text(rev_name),
                SqlValue::Int(post.id),
            ],
        )
        .await?;
    Ok(res.last_insert_id)
}

/// Fetch all revisions for a post (`wp_get_post_revisions`).
pub async fn get_post_revisions(db: &WpDb, post_id: i64) -> Result<Vec<WpPost>, CoreError> {
    let table = db.table("posts")?;
    let sql = format!(
        "SELECT {POST_COLUMNS} FROM {table} \
         WHERE post_parent = ?1 AND post_type = 'revision' ORDER BY ID DESC"
    );
    let rows = db.query_rows(sql, vec![SqlValue::Int(post_id)]).await?;
    Ok(rows.into_iter().filter_map(WpPost::from_row).collect())
}
