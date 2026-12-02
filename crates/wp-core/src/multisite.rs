//! WordPress Multisite Network & Blogs (`wp-includes/{ms-blogs,ms-site,ms-network}.php`).

use serde::Serialize;
use wp_db::WpDb;

use crate::CoreError;

/// Represents a site in a WordPress Multisite network (`WP_Site`).
#[derive(Debug, Clone, Serialize)]
pub struct WpSite {
    pub blog_id: i64,
    pub site_id: i64,
    pub domain: String,
    pub path: String,
    pub registered: String,
    pub public: i64,
}

/// Compute the table prefix for a given `blog_id` (`$wpdb->get_blog_prefix()`).
pub fn get_blog_prefix(base_prefix: &str, blog_id: i64) -> String {
    if blog_id <= 1 {
        base_prefix.to_string()
    } else {
        format!("{base_prefix}{blog_id}_")
    }
}

/// Fetch all sites in a Multisite network (`get_sites`). Returns empty vec if not multisite.
pub async fn get_sites(db: &WpDb) -> Result<Vec<WpSite>, CoreError> {
    let table = db.table("blogs")?;
    let sql = format!(
        "SELECT blog_id, site_id, domain, path, registered, public FROM {table} ORDER BY blog_id ASC"
    );
    match db.query_rows(sql, vec![]).await {
        Ok(rows) => Ok(rows
            .into_iter()
            .filter_map(|r| {
                let mut it = r.into_iter();
                Some(WpSite {
                    blog_id: it.next()?.as_i64()?,
                    site_id: it.next()?.as_i64().unwrap_or(1),
                    domain: it.next()?.into_string_lossy(),
                    path: it.next()?.into_string_lossy(),
                    registered: it.next()?.into_string_lossy(),
                    public: it.next()?.as_i64().unwrap_or(1),
                })
            })
            .collect()),
        // Single-site installs do not have `wp_blogs` table.
        Err(_) => Ok(vec![]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn computes_multisite_table_prefixes() {
        assert_eq!(get_blog_prefix("wp_", 1), "wp_");
        assert_eq!(get_blog_prefix("wp_", 2), "wp_2_");
        assert_eq!(get_blog_prefix("wp_", 15), "wp_15_");
    }
}
