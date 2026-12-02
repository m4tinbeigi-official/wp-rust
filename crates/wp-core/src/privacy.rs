//! WordPress Privacy & Personal Data Export (`wp-admin/export-personal-data.php`).

use serde::Serialize;
use wp_db::{SqlValue, WpDb};

use crate::comment::WpComment;
use crate::user::{get_user_by_email, WpUser};
use crate::CoreError;

#[derive(Debug, Serialize)]
pub struct PersonalDataExport {
    pub email: String,
    pub user: Option<WpUser>,
    pub comments: Vec<WpComment>,
}

/// Collect all personal data (user record + comments) associated with `email`.
pub async fn export_personal_data(
    db: &WpDb,
    email: &str,
) -> Result<PersonalDataExport, CoreError> {
    let user = get_user_by_email(db, email).await?;
    let comments_table = db.table("comments")?;
    let sql = format!(
        "SELECT comment_ID, comment_post_ID, comment_author, comment_author_email, \
         comment_author_url, comment_date, comment_date_gmt, comment_content, \
         comment_approved, comment_parent, user_id \
         FROM {comments_table} WHERE comment_author_email = ?1 ORDER BY comment_ID ASC"
    );
    let rows = db
        .query_rows(sql, vec![SqlValue::Text(email.to_string())])
        .await?;

    let comments = rows
        .into_iter()
        .filter_map(|r| {
            let mut it = r.into_iter();
            Some(WpComment {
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
        })
        .collect();

    Ok(PersonalDataExport {
        email: email.to_string(),
        user,
        comments,
    })
}
