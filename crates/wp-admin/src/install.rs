//! WordPress Installer & Site Health (`wp-admin/install.php`, `wp-admin/site-health.php`).

use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{Html, IntoResponse, Redirect};
use axum::{Form, Router};
use axum::routing::get;
use serde::Deserialize;
use wp_auth::password::wp_hash_password;
use wp_auth::routes::{extract_current_user, AuthState};
use wp_core::options::OptionStore;
use wp_core::post::{insert_post, NewPost};
use wp_core::user::create_user;
use wp_db::schema::install_schema;
use wp_db::{SqlValue, WpDb};
use wp_formatting::esc_html;

use crate::admin_layout;

#[derive(Deserialize)]
pub struct InstallForm {
    pub blog_title: String,
    pub user_name: String,
    pub admin_password: String,
    pub admin_email: String,
}

pub fn install_routes() -> Router<AuthState> {
    Router::new()
        .route("/wp-admin/install.php", get(install_get).post(install_post))
        .route("/wp-admin/site-health.php", get(site_health_handler))
}

/// Programmatic WordPress installation (`wp_install`).
pub async fn run_wp_install(
    db: &WpDb,
    siteurl: &str,
    blog_title: &str,
    admin_login: &str,
    admin_password: &str,
    admin_email: &str,
) -> Result<(), String> {
    install_schema(db).await.map_err(|e| e.to_string())?;

    let opts = OptionStore::new(db.clone());
    let defaults = [
        ("siteurl", siteurl),
        ("home", siteurl),
        ("blogname", blog_title),
        ("blogdescription", "Just another WordPress site (on Rust)"),
        ("admin_email", admin_email),
        ("posts_per_page", "10"),
        ("users_can_register", "0"),
    ];
    for (k, v) in defaults {
        opts.update_option(k, v).await.map_err(|e| e.to_string())?;
    }

    // Create default "Uncategorized" category if no terms exist.
    let terms_table = db.table("terms").map_err(|e| e.to_string())?;
    let tt_table = db.table("term_taxonomy").map_err(|e| e.to_string())?;
    let tr_table = db.table("term_relationships").map_err(|e| e.to_string())?;

    let existing_terms = db
        .query_rows(format!("SELECT COUNT(*) FROM {terms_table}"), vec![])
        .await
        .map_err(|e| e.to_string())?;
    let term_count = existing_terms
        .first()
        .and_then(|r| r.first())
        .and_then(|v| v.as_i64())
        .unwrap_or(0);

    let mut default_tt_id = 1;
    if term_count == 0 {
        let term_res = db
            .execute(
                format!("INSERT INTO {terms_table} (name, slug, term_group) VALUES ('Uncategorized', 'uncategorized', 0)"),
                vec![],
            )
            .await
            .map_err(|e| e.to_string())?;
        let tt_res = db
            .execute(
                format!("INSERT INTO {tt_table} (term_id, taxonomy, description, parent, count) VALUES (?1, 'category', '', 0, 1)"),
                vec![SqlValue::Int(term_res.last_insert_id)],
            )
            .await
            .map_err(|e| e.to_string())?;
        default_tt_id = tt_res.last_insert_id;
    }

    let hash = wp_hash_password(admin_password);
    let user_id = create_user(
        db,
        db.prefix(),
        admin_login,
        admin_email,
        &hash,
        admin_login,
        "administrator",
    )
    .await
    .map_err(|e| e.to_string())?;

    let post_id = insert_post(
        db,
        NewPost {
            post_author: user_id,
            post_title: "Hello world!".to_string(),
            post_content: "<!-- wp:paragraph -->\n<p>Welcome to WordPress on Rust. This is your first post.</p>\n<!-- /wp:paragraph -->".to_string(),
            post_excerpt: String::new(),
            post_status: "publish".to_string(),
            post_type: "post".to_string(),
            post_name: "hello-world".to_string(),
            post_parent: 0,
        },
    )
    .await
    .map_err(|e| e.to_string())?;

    let _ = db
        .execute(
            format!("INSERT OR IGNORE INTO {tr_table} (object_id, term_taxonomy_id, term_order) VALUES (?1, ?2, 0)"),
            vec![SqlValue::Int(post_id), SqlValue::Int(default_tt_id)],
        )
        .await;

    Ok(())
}

async fn install_get(State(state): State<AuthState>) -> impl IntoResponse {
    if state
        .core
        .options
        .get_option("blogname")
        .await
        .ok()
        .flatten()
        .is_some()
    {
        return Html(
            "<h1>Already Installed</h1><p>WordPress is already installed. <a href=\"/wp-login.php\">Log In</a></p>"
                .to_string(),
        )
        .into_response();
    }

    Html(
        r#"<!DOCTYPE html>
<html lang="en"><head><meta charset="utf-8" /><title>WordPress Rust Installation</title>
<style>body{font-family:system-ui,sans-serif;max-width:480px;margin:3rem auto;padding:1.5rem;background:#f0f0f1;}form{background:#fff;padding:24px;border:1px solid #c3c4c7;}label{display:block;margin:10px 0 4px;font-weight:600;}input{width:100%;padding:8px;box-sizing:border-box;}button{margin-top:16px;padding:10px 18px;background:#2271b1;color:#fff;border:0;cursor:pointer;}</style>
</head><body>
<h1>wp-rust 5-Minute Installer</h1>
<form method="post" action="/wp-admin/install.php">
  <label>Site Title</label><input type="text" name="blog_title" required />
  <label>Admin Username</label><input type="text" name="user_name" required />
  <label>Password</label><input type="password" name="admin_password" required />
  <label>Your Email</label><input type="email" name="admin_email" required />
  <button type="submit">Install WordPress</button>
</form></body></html>"#.to_string(),
    )
    .into_response()
}

async fn install_post(
    State(state): State<AuthState>,
    Form(form): Form<InstallForm>,
) -> impl IntoResponse {
    match run_wp_install(
        &state.core.db,
        "http://127.0.0.1:8088",
        &form.blog_title,
        &form.user_name,
        &form.admin_password,
        &form.admin_email,
    )
    .await
    {
        Ok(()) => Redirect::to("/wp-login.php").into_response(),
        Err(err) => (StatusCode::INTERNAL_SERVER_ERROR, esc_html(&err)).into_response(),
    }
}

async fn site_health_handler(
    State(state): State<AuthState>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let Some((user, caps)) = extract_current_user(&state, &headers).await else {
        return Redirect::to("/wp-login.php").into_response();
    };
    if !caps.can("manage_options") {
        return (StatusCode::FORBIDDEN, "Insufficient permissions").into_response();
    }

    let db_ok = state.core.db.health_check().await.is_ok();
    let uploads_exists = state.wp_root.join("wp-content/uploads").exists();
    let body = format!(
        r#"<div class="card">
  <h2>Site Health Status</h2>
  <ul>
    <li><strong>Engine:</strong> wp-rust (Native Rust / Axum)</li>
    <li><strong>Database Connectivity:</strong> {}</li>
    <li><strong>Uploads Directory:</strong> {}</li>
    <li><strong>Table Prefix:</strong> {}</li>
  </ul>
</div>"#,
        if db_ok { "Connected (OK)" } else { "Error" },
        if uploads_exists { "Present" } else { "Missing" },
        esc_html(&state.table_prefix),
    );
    Html(admin_layout("Site Health", &user.user_login, &body)).into_response()
}
