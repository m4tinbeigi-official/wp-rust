//! WordPress Database Schema (`wp-admin/includes/schema.php`).

use crate::{DbError, WpDb};

/// Create all standard WordPress tables if they do not already exist.
pub async fn install_schema(db: &WpDb) -> Result<(), DbError> {
    let options = db.table("options")?;
    let users = db.table("users")?;
    let usermeta = db.table("usermeta")?;
    let posts = db.table("posts")?;
    let postmeta = db.table("postmeta")?;
    let terms = db.table("terms")?;
    let term_taxonomy = db.table("term_taxonomy")?;
    let term_relationships = db.table("term_relationships")?;
    let termmeta = db.table("termmeta")?;
    let comments = db.table("comments")?;
    let commentmeta = db.table("commentmeta")?;
    let links = db.table("links")?;

    let statements = [
        format!(
            "CREATE TABLE IF NOT EXISTS {options} (
                option_id INTEGER PRIMARY KEY AUTOINCREMENT,
                option_name TEXT NOT NULL UNIQUE,
                option_value TEXT NOT NULL,
                autoload TEXT NOT NULL DEFAULT 'yes'
            )"
        ),
        format!(
            "CREATE TABLE IF NOT EXISTS {users} (
                ID INTEGER PRIMARY KEY AUTOINCREMENT,
                user_login TEXT NOT NULL UNIQUE,
                user_pass TEXT NOT NULL,
                user_nicename TEXT NOT NULL DEFAULT '',
                user_email TEXT NOT NULL DEFAULT '',
                user_url TEXT NOT NULL DEFAULT '',
                user_registered TEXT NOT NULL DEFAULT '',
                user_activation_key TEXT NOT NULL DEFAULT '',
                user_status INTEGER NOT NULL DEFAULT 0,
                display_name TEXT NOT NULL DEFAULT ''
            )"
        ),
        format!(
            "CREATE TABLE IF NOT EXISTS {usermeta} (
                umeta_id INTEGER PRIMARY KEY AUTOINCREMENT,
                user_id INTEGER NOT NULL DEFAULT 0,
                meta_key TEXT,
                meta_value TEXT
            )"
        ),
        format!(
            "CREATE TABLE IF NOT EXISTS {posts} (
                ID INTEGER PRIMARY KEY AUTOINCREMENT,
                post_author INTEGER NOT NULL DEFAULT 0,
                post_date TEXT NOT NULL DEFAULT '',
                post_date_gmt TEXT NOT NULL DEFAULT '',
                post_content TEXT NOT NULL DEFAULT '',
                post_title TEXT NOT NULL DEFAULT '',
                post_excerpt TEXT NOT NULL DEFAULT '',
                post_status TEXT NOT NULL DEFAULT 'publish',
                comment_status TEXT NOT NULL DEFAULT 'open',
                ping_status TEXT NOT NULL DEFAULT 'open',
                post_password TEXT NOT NULL DEFAULT '',
                post_name TEXT NOT NULL DEFAULT '',
                to_ping TEXT NOT NULL DEFAULT '',
                pinged TEXT NOT NULL DEFAULT '',
                post_modified TEXT NOT NULL DEFAULT '',
                post_modified_gmt TEXT NOT NULL DEFAULT '',
                post_content_filtered TEXT NOT NULL DEFAULT '',
                post_parent INTEGER NOT NULL DEFAULT 0,
                guid TEXT NOT NULL DEFAULT '',
                menu_order INTEGER NOT NULL DEFAULT 0,
                post_type TEXT NOT NULL DEFAULT 'post',
                post_mime_type TEXT NOT NULL DEFAULT '',
                comment_count INTEGER NOT NULL DEFAULT 0
            )"
        ),
        format!(
            "CREATE TABLE IF NOT EXISTS {postmeta} (
                meta_id INTEGER PRIMARY KEY AUTOINCREMENT,
                post_id INTEGER NOT NULL DEFAULT 0,
                meta_key TEXT,
                meta_value TEXT
            )"
        ),
        format!(
            "CREATE TABLE IF NOT EXISTS {terms} (
                term_id INTEGER PRIMARY KEY AUTOINCREMENT,
                name TEXT NOT NULL DEFAULT '',
                slug TEXT NOT NULL DEFAULT '',
                term_group INTEGER NOT NULL DEFAULT 0
            )"
        ),
        format!(
            "CREATE TABLE IF NOT EXISTS {term_taxonomy} (
                term_taxonomy_id INTEGER PRIMARY KEY AUTOINCREMENT,
                term_id INTEGER NOT NULL DEFAULT 0,
                taxonomy TEXT NOT NULL DEFAULT '',
                description TEXT NOT NULL DEFAULT '',
                parent INTEGER NOT NULL DEFAULT 0,
                count INTEGER NOT NULL DEFAULT 0
            )"
        ),
        format!(
            "CREATE TABLE IF NOT EXISTS {term_relationships} (
                object_id INTEGER NOT NULL DEFAULT 0,
                term_taxonomy_id INTEGER NOT NULL DEFAULT 0,
                term_order INTEGER NOT NULL DEFAULT 0,
                PRIMARY KEY (object_id, term_taxonomy_id)
            )"
        ),
        format!(
            "CREATE TABLE IF NOT EXISTS {termmeta} (
                meta_id INTEGER PRIMARY KEY AUTOINCREMENT,
                term_id INTEGER NOT NULL DEFAULT 0,
                meta_key TEXT,
                meta_value TEXT
            )"
        ),
        format!(
            "CREATE TABLE IF NOT EXISTS {comments} (
                comment_ID INTEGER PRIMARY KEY AUTOINCREMENT,
                comment_post_ID INTEGER NOT NULL DEFAULT 0,
                comment_author TEXT NOT NULL DEFAULT '',
                comment_author_email TEXT NOT NULL DEFAULT '',
                comment_author_url TEXT NOT NULL DEFAULT '',
                comment_author_IP TEXT NOT NULL DEFAULT '',
                comment_date TEXT NOT NULL DEFAULT '',
                comment_date_gmt TEXT NOT NULL DEFAULT '',
                comment_content TEXT NOT NULL DEFAULT '',
                comment_karma INTEGER NOT NULL DEFAULT 0,
                comment_approved TEXT NOT NULL DEFAULT '1',
                comment_agent TEXT NOT NULL DEFAULT '',
                comment_type TEXT NOT NULL DEFAULT 'comment',
                comment_parent INTEGER NOT NULL DEFAULT 0,
                user_id INTEGER NOT NULL DEFAULT 0
            )"
        ),
        format!(
            "CREATE TABLE IF NOT EXISTS {commentmeta} (
                meta_id INTEGER PRIMARY KEY AUTOINCREMENT,
                comment_id INTEGER NOT NULL DEFAULT 0,
                meta_key TEXT,
                meta_value TEXT
            )"
        ),
        format!(
            "CREATE TABLE IF NOT EXISTS {links} (
                link_id INTEGER PRIMARY KEY AUTOINCREMENT,
                link_url TEXT NOT NULL DEFAULT '',
                link_name TEXT NOT NULL DEFAULT '',
                link_image TEXT NOT NULL DEFAULT '',
                link_target TEXT NOT NULL DEFAULT '',
                link_description TEXT NOT NULL DEFAULT '',
                link_visible TEXT NOT NULL DEFAULT 'Y',
                link_owner INTEGER NOT NULL DEFAULT 1,
                link_rating INTEGER NOT NULL DEFAULT 0,
                link_updated TEXT NOT NULL DEFAULT '',
                link_rel TEXT NOT NULL DEFAULT '',
                link_notes TEXT NOT NULL DEFAULT '',
                link_rss TEXT NOT NULL DEFAULT ''
            )"
        ),
    ];

    for sql in statements {
        db.execute(sql, vec![]).await?;
    }

    Ok(())
}
