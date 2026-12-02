//! WordPress Taxonomy API (`wp-includes/taxonomy.php` and `category.php`).

use serde::Serialize;
use wp_db::{SqlValue, WpDb};

use crate::CoreError;

/// Joined `wp_terms` + `wp_term_taxonomy` record (`WP_Term`).
#[derive(Debug, Clone, Serialize)]
pub struct WpTerm {
    pub term_id: i64,
    pub name: String,
    pub slug: String,
    pub term_taxonomy_id: i64,
    pub taxonomy: String,
    pub description: String,
    pub parent: i64,
    pub count: i64,
}

impl WpTerm {
    fn from_row(row: Vec<SqlValue>) -> Option<Self> {
        let mut it = row.into_iter();
        Some(Self {
            term_id: it.next()?.as_i64()?,
            name: it.next()?.into_string_lossy(),
            slug: it.next()?.into_string_lossy(),
            term_taxonomy_id: it.next()?.as_i64().unwrap_or(0),
            taxonomy: it.next()?.into_string_lossy(),
            description: it.next()?.into_string_lossy(),
            parent: it.next()?.as_i64().unwrap_or(0),
            count: it.next()?.as_i64().unwrap_or(0),
        })
    }
}

/// Equivalent to `get_terms(['taxonomy' => $taxonomy])`.
pub async fn get_terms(db: &WpDb, taxonomy: &str) -> Result<Vec<WpTerm>, CoreError> {
    let terms = db.table("terms")?;
    let tt = db.table("term_taxonomy")?;
    let sql = format!(
        "SELECT t.term_id, t.name, t.slug, tt.term_taxonomy_id, tt.taxonomy, \
         tt.description, tt.parent, tt.count \
         FROM {terms} t \
         INNER JOIN {tt} tt ON t.term_id = tt.term_id \
         WHERE tt.taxonomy = ?1 \
         ORDER BY t.name ASC"
    );
    let rows = db
        .query_rows(sql, vec![SqlValue::Text(taxonomy.to_string())])
        .await?;
    Ok(rows.into_iter().filter_map(WpTerm::from_row).collect())
}

/// Equivalent to `wp_get_object_terms($object_id, $taxonomy)`.
pub async fn get_object_terms(
    db: &WpDb,
    object_id: i64,
    taxonomy: &str,
) -> Result<Vec<WpTerm>, CoreError> {
    let terms = db.table("terms")?;
    let tt = db.table("term_taxonomy")?;
    let tr = db.table("term_relationships")?;
    let sql = format!(
        "SELECT t.term_id, t.name, t.slug, tt.term_taxonomy_id, tt.taxonomy, \
         tt.description, tt.parent, tt.count \
         FROM {terms} t \
         INNER JOIN {tt} tt ON t.term_id = tt.term_id \
         INNER JOIN {tr} tr ON tt.term_taxonomy_id = tr.term_taxonomy_id \
         WHERE tr.object_id = ?1 AND tt.taxonomy = ?2 \
         ORDER BY t.name ASC"
    );
    let rows = db
        .query_rows(
            sql,
            vec![SqlValue::Int(object_id), SqlValue::Text(taxonomy.to_string())],
        )
        .await?;
    Ok(rows.into_iter().filter_map(WpTerm::from_row).collect())
}

/// Insert a new term and taxonomy entry (`wp_insert_term`).
pub async fn insert_term(
    db: &WpDb,
    name: &str,
    slug: &str,
    taxonomy: &str,
    description: &str,
) -> Result<i64, CoreError> {
    let terms = db.table("terms")?;
    let tt = db.table("term_taxonomy")?;

    let term_res = db
        .execute(
            format!("INSERT INTO {terms} (name, slug, term_group) VALUES (?1, ?2, 0)"),
            vec![
                SqlValue::Text(name.to_string()),
                SqlValue::Text(slug.to_string()),
            ],
        )
        .await?;

    let tt_res = db
        .execute(
            format!(
                "INSERT INTO {tt} (term_id, taxonomy, description, parent, count) \
                 VALUES (?1, ?2, ?3, 0, 0)"
            ),
            vec![
                SqlValue::Int(term_res.last_insert_id),
                SqlValue::Text(taxonomy.to_string()),
                SqlValue::Text(description.to_string()),
            ],
        )
        .await?;

    Ok(tt_res.last_insert_id)
}
