//! WordPress Query Engine (`wp-includes/class-wp-query.php`).

use serde::{Deserialize, Serialize};
use wp_db::{SqlValue, WpDb};

use crate::post::{WpPost, POST_COLUMNS};
use crate::CoreError;

/// Parameters accepted by `WpQuery` (subset of `WP_Query` args).
#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct WpQueryArgs {
    pub post_type: String,
    pub post_status: String,
    pub posts_per_page: i64,
    pub paged: i64,
    pub search: Option<String>,
    pub order: String,
    pub orderby: String,
}

impl Default for WpQueryArgs {
    fn default() -> Self {
        Self {
            post_type: "post".to_string(),
            post_status: "publish".to_string(),
            posts_per_page: 10,
            paged: 1,
            search: None,
            order: "DESC".to_string(),
            orderby: "post_date".to_string(),
        }
    }
}

/// Result of executing a `WpQuery`.
#[derive(Debug, Clone, Serialize)]
pub struct WpQueryResult {
    pub posts: Vec<WpPost>,
    pub found_posts: i64,
    pub max_num_pages: i64,
    pub paged: i64,
}

/// Executes a parameterized WordPress post query with pagination.
pub async fn run_query(db: &WpDb, args: WpQueryArgs) -> Result<WpQueryResult, CoreError> {
    let table = db.table("posts")?;
    let per_page = args.posts_per_page.clamp(1, 100);
    let paged = args.paged.max(1);
    let offset = (paged - 1) * per_page;

    let order_dir = if args.order.eq_ignore_ascii_case("ASC") {
        "ASC"
    } else {
        "DESC"
    };
    let order_col = match args.orderby.as_str() {
        "ID" | "id" => "ID",
        "title" | "post_title" => "post_title",
        "modified" | "post_modified" => "post_modified",
        "menu_order" => "menu_order",
        _ => "post_date",
    };

    let mut params = vec![
        SqlValue::Text(args.post_type),
        SqlValue::Text(args.post_status),
    ];

    let search_clause = if let Some(ref s) = args.search {
        let trimmed = s.trim();
        if trimmed.is_empty() {
            String::new()
        } else {
            let pattern = format!("%{trimmed}%");
            params.push(SqlValue::Text(pattern.clone()));
            params.push(SqlValue::Text(pattern));
            " AND (post_title LIKE ?3 OR post_content LIKE ?4)".to_string()
        }
    } else {
        String::new()
    };

    let count_sql = format!(
        "SELECT COUNT(*) FROM {table} WHERE post_type = ?1 AND post_status = ?2{search_clause}"
    );
    let count_rows = db.query_rows(count_sql, params.clone()).await?;
    let found_posts = count_rows
        .into_iter()
        .next()
        .and_then(|r| r.into_iter().next())
        .and_then(|v| v.as_i64())
        .unwrap_or(0);

    let limit_idx = params.len() + 1;
    let offset_idx = params.len() + 2;
    params.push(SqlValue::Int(per_page));
    params.push(SqlValue::Int(offset));

    let sql = format!(
        "SELECT {POST_COLUMNS} FROM {table} \
         WHERE post_type = ?1 AND post_status = ?2{search_clause} \
         ORDER BY {order_col} {order_dir} LIMIT ?{limit_idx} OFFSET ?{offset_idx}"
    );
    let rows = db.query_rows(sql, params).await?;
    let posts: Vec<WpPost> = rows.into_iter().filter_map(WpPost::from_row).collect();
    let max_num_pages = if found_posts == 0 {
        0
    } else {
        (found_posts + per_page - 1) / per_page
    };

    Ok(WpQueryResult {
        posts,
        found_posts,
        max_num_pages,
        paged,
    })
}

/// Query published posts belonging to a taxonomy term slug (e.g. category archive).
pub async fn query_posts_by_term(
    db: &WpDb,
    taxonomy: &str,
    slug: &str,
    limit: i64,
) -> Result<Vec<WpPost>, CoreError> {
    let posts = db.table("posts")?;
    let tr = db.table("term_relationships")?;
    let tt = db.table("term_taxonomy")?;
    let terms = db.table("terms")?;
    let sql = format!(
        "SELECT p.ID, p.post_author, p.post_date, p.post_date_gmt, p.post_content, \
         p.post_title, p.post_excerpt, p.post_status, p.comment_status, p.ping_status, p.post_name, \
         p.post_modified, p.post_modified_gmt, p.post_parent, p.guid, p.menu_order, p.post_type, \
         p.post_mime_type, p.comment_count \
         FROM {posts} p \
         INNER JOIN {tr} tr ON p.ID = tr.object_id \
         INNER JOIN {tt} tt ON tr.term_taxonomy_id = tt.term_taxonomy_id \
         INNER JOIN {terms} t ON tt.term_id = t.term_id \
         WHERE tt.taxonomy = ?1 AND t.slug = ?2 AND p.post_status = 'publish' AND p.post_type = 'post' \
         ORDER BY p.post_date DESC LIMIT ?3"
    );
    let rows = db
        .query_rows(
            sql,
            vec![
                SqlValue::Text(taxonomy.to_string()),
                SqlValue::Text(slug.to_string()),
                SqlValue::Int(limit.clamp(1, 100)),
            ],
        )
        .await?;
    Ok(rows.into_iter().filter_map(WpPost::from_row).collect())
}
