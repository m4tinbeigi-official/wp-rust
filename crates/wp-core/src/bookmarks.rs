//! WordPress Bookmarks / Links API (`wp-includes/bookmark.php`).

use serde::Serialize;
use wp_db::{SqlValue, WpDb};

use crate::CoreError;

/// Represents a row in `wp_links`.
#[derive(Debug, Clone, Serialize)]
pub struct WpLink {
    pub link_id: i64,
    pub link_url: String,
    pub link_name: String,
    pub link_description: String,
    pub link_visible: String,
}

/// Fetch visible bookmarks (`get_bookmarks`).
pub async fn get_bookmarks(db: &WpDb) -> Result<Vec<WpLink>, CoreError> {
    let table = db.table("links")?;
    let sql = format!(
        "SELECT link_id, link_url, link_name, link_description, link_visible \
         FROM {table} WHERE link_visible = 'Y' ORDER BY link_name ASC"
    );
    let rows = db.query_rows(sql, vec![]).await?;
    Ok(rows
        .into_iter()
        .filter_map(|r| {
            let mut it = r.into_iter();
            Some(WpLink {
                link_id: it.next()?.as_i64()?,
                link_url: it.next()?.into_string_lossy(),
                link_name: it.next()?.into_string_lossy(),
                link_description: it.next()?.into_string_lossy(),
                link_visible: it.next()?.into_string_lossy(),
            })
        })
        .collect())
}

/// Insert a new bookmark (`wp_insert_link`).
pub async fn insert_bookmark(
    db: &WpDb,
    name: &str,
    url: &str,
    description: &str,
) -> Result<i64, CoreError> {
    let table = db.table("links")?;
    let sql = format!(
        "INSERT INTO {table} (link_url, link_name, link_description, link_visible, link_owner) \
         VALUES (?1, ?2, ?3, 'Y', 1)"
    );
    let res = db
        .execute(
            sql,
            vec![
                SqlValue::Text(url.to_string()),
                SqlValue::Text(name.to_string()),
                SqlValue::Text(description.to_string()),
            ],
        )
        .await?;
    Ok(res.last_insert_id)
}
