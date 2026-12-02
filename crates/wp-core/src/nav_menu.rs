//! WordPress Navigation Menus (`wp-includes/nav-menu.php`).

use serde::Serialize;
use wp_db::{SqlValue, WpDb};

use crate::taxonomy::{get_terms, WpTerm};
use crate::CoreError;

/// A single navigation menu item (`wp_get_nav_menu_items`).
#[derive(Debug, Clone, Serialize)]
pub struct WpNavMenuItem {
    pub id: i64,
    pub title: String,
    pub menu_order: i64,
    pub url: String,
    pub parent_item_id: i64,
}

/// List all registered navigation menus (`wp_get_nav_menus`).
pub async fn get_nav_menus(db: &WpDb) -> Result<Vec<WpTerm>, CoreError> {
    get_terms(db, "nav_menu").await
}

/// Fetch items belonging to a navigation menu by `term_taxonomy_id` (`wp_get_nav_menu_items`).
pub async fn get_nav_menu_items(
    db: &WpDb,
    menu_term_taxonomy_id: i64,
) -> Result<Vec<WpNavMenuItem>, CoreError> {
    let posts = db.table("posts")?;
    let tr = db.table("term_relationships")?;
    let postmeta = db.table("postmeta")?;

    let sql = format!(
        "SELECT p.ID, p.post_title, p.menu_order, \
         COALESCE((SELECT meta_value FROM {postmeta} pm WHERE pm.post_id = p.ID AND pm.meta_key = '_menu_item_url' LIMIT 1), ''), \
         COALESCE((SELECT meta_value FROM {postmeta} pm WHERE pm.post_id = p.ID AND pm.meta_key = '_menu_item_menu_item_parent' LIMIT 1), '0') \
         FROM {posts} p \
         INNER JOIN {tr} tr ON p.ID = tr.object_id \
         WHERE tr.term_taxonomy_id = ?1 AND p.post_type = 'nav_menu_item' AND p.post_status = 'publish' \
         ORDER BY p.menu_order ASC"
    );
    let rows = db
        .query_rows(sql, vec![SqlValue::Int(menu_term_taxonomy_id)])
        .await?;

    let mut items = Vec::with_capacity(rows.len());
    for row in rows {
        let mut it = row.into_iter();
        if let (Some(id), Some(title), Some(order), Some(url), Some(parent)) =
            (it.next(), it.next(), it.next(), it.next(), it.next())
        {
            items.push(WpNavMenuItem {
                id: id.as_i64().unwrap_or(0),
                title: title.into_string_lossy(),
                menu_order: order.as_i64().unwrap_or(0),
                url: url.into_string_lossy(),
                parent_item_id: parent.as_i64().unwrap_or(0),
            });
        }
    }
    Ok(items)
}
