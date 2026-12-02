//! Additional WordPress Admin screens (`post.php`, `edit-tags.php`, `export.php`, `admin-ajax.php`, `themes.php`).

use axum::extract::{Query, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{Html, IntoResponse, Redirect};
use axum::routing::get;
use axum::{Form, Json, Router};
use serde::Deserialize;
use wp_auth::routes::{extract_current_user, AuthState};
use wp_core::bookmarks::{get_bookmarks, insert_bookmark};
use wp_core::multisite::get_sites;
use wp_core::nav_menu::get_nav_menus;
use wp_core::post::{delete_post, get_post, update_post};
use wp_core::privacy::export_personal_data;
use wp_core::query::{run_query, WpQueryArgs};
use wp_core::revision::save_post_revision;
use wp_core::taxonomy::{get_terms, insert_term};
use wp_formatting::{esc_attr, esc_html, sanitize_title};
use wp_hooks::plugins::{HelloRustPlugin, PluginManager};
use wp_hooks::HookRegistry;

use crate::admin_layout;

#[derive(Deserialize)]
struct PostEditQuery {
    post: i64,
    action: Option<String>,
}

#[derive(Deserialize)]
struct PostEditForm {
    nonce: String,
    post_id: i64,
    post_title: String,
    post_content: String,
    post_status: String,
}

#[derive(Deserialize)]
struct NewTagForm {
    nonce: String,
    tag_name: String,
    slug: String,
    description: String,
}

#[derive(Deserialize)]
struct AjaxQuery {
    action: Option<String>,
}

pub fn extra_admin_routes() -> Router<AuthState> {
    Router::new()
        .route("/wp-admin/post.php", get(post_edit_get).post(post_edit_post))
        .route(
            "/wp-admin/edit-tags.php",
            get(edit_tags_handler).post(create_tag_handler),
        )
        .route("/wp-admin/export.php", get(export_wxr_handler))
        .route(
            "/wp-admin/admin-ajax.php",
            get(admin_ajax_handler).post(admin_ajax_handler),
        )
        .route("/wp-admin/themes.php", get(themes_handler))
        .route("/wp-admin/plugins.php", get(plugins_admin_handler))
        .route("/wp-admin/nav-menus.php", get(nav_menus_admin_handler))
        .route("/wp-admin/network/index.php", get(network_sites_handler))
        .route("/wp-admin/network/sites.php", get(network_sites_handler))
        .route(
            "/wp-admin/options-reading.php",
            get(options_reading_get).post(options_reading_post),
        )
        .route(
            "/wp-admin/options-permalink.php",
            get(options_permalink_get).post(options_permalink_post),
        )
        .route(
            "/wp-admin/export-personal-data.php",
            get(privacy_export_get).post(privacy_export_post),
        )
        .route(
            "/wp-admin/link-manager.php",
            get(links_get).post(links_post),
        )
}

async fn post_edit_get(
    State(state): State<AuthState>,
    headers: HeaderMap,
    Query(q): Query<PostEditQuery>,
) -> impl IntoResponse {
    let Some((user, caps)) = extract_current_user(&state, &headers).await else {
        return Redirect::to("/wp-login.php").into_response();
    };
    if !caps.can("edit_posts") {
        return (StatusCode::FORBIDDEN, "Insufficient permissions").into_response();
    }

    if q.action.as_deref() == Some("delete") && caps.can("delete_posts") {
        let _ = delete_post(&state.core.db, q.post).await;
        return Redirect::to("/wp-admin/edit.php").into_response();
    }

    let Ok(Some(post)) = get_post(&state.core.db, q.post).await else {
        return (StatusCode::NOT_FOUND, "Post not found").into_response();
    };
    let nonce = state.sessions.create_nonce(user.id, "wp_admin_edit_post");

    let body = format!(
        r#"<div class="card">
  <form method="post" action="/wp-admin/post.php">
    <input type="hidden" name="nonce" value="{nonce}" />
    <input type="hidden" name="post_id" value="{}" />
    <label for="post_title">Title</label>
    <input type="text" id="post_title" name="post_title" value="{}" required />
    <label for="post_content">Content</label>
    <textarea id="post_content" name="post_content" rows="10">{}</textarea>
    <label for="post_status">Status</label>
    <select id="post_status" name="post_status">
      <option value="publish" {}>Published</option>
      <option value="draft" {}>Draft</option>
    </select>
    <br />
    <button type="submit">Update</button>
  </form>
</div>"#,
        post.id,
        esc_attr(&post.post_title),
        esc_html(&post.post_content),
        if post.post_status == "publish" { "selected" } else { "" },
        if post.post_status == "draft" { "selected" } else { "" },
    );
    Html(admin_layout("Edit Post", &user.user_login, &body)).into_response()
}

async fn post_edit_post(
    State(state): State<AuthState>,
    headers: HeaderMap,
    Form(form): Form<PostEditForm>,
) -> impl IntoResponse {
    let Some((user, caps)) = extract_current_user(&state, &headers).await else {
        return Redirect::to("/wp-login.php").into_response();
    };
    if !caps.can("edit_posts") {
        return (StatusCode::FORBIDDEN, "Insufficient permissions").into_response();
    }
    if !state
        .sessions
        .verify_nonce(&form.nonce, user.id, "wp_admin_edit_post")
    {
        return (StatusCode::BAD_REQUEST, "Invalid security nonce").into_response();
    }

    if let Ok(Some(existing)) = get_post(&state.core.db, form.post_id).await {
        let _ = save_post_revision(&state.core.db, &existing).await;
    }

    match update_post(
        &state.core.db,
        form.post_id,
        &form.post_title,
        &form.post_content,
        &form.post_status,
    )
    .await
    {
        Ok(_) => Redirect::to("/wp-admin/edit.php").into_response(),
        Err(err) => (StatusCode::INTERNAL_SERVER_ERROR, err.to_string()).into_response(),
    }
}

async fn edit_tags_handler(
    State(state): State<AuthState>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let Some((user, caps)) = extract_current_user(&state, &headers).await else {
        return Redirect::to("/wp-login.php").into_response();
    };
    if !caps.can("edit_posts") {
        return (StatusCode::FORBIDDEN, "Insufficient permissions").into_response();
    }

    let cats = get_terms(&state.core.db, "category").await.unwrap_or_default();
    let mut rows = String::new();
    for t in cats {
        rows.push_str(&format!(
            "<tr><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>",
            t.term_id,
            esc_html(&t.name),
            esc_html(&t.slug),
            t.count
        ));
    }
    let nonce = state.sessions.create_nonce(user.id, "wp_admin_new_tag");
    let body = format!(
        r#"<table><thead><tr><th>ID</th><th>Name</th><th>Slug</th><th>Count</th></tr></thead><tbody>{rows}</tbody></table>
<div class="card" style="margin-top:20px">
  <h3>Add New Category</h3>
  <form method="post" action="/wp-admin/edit-tags.php">
    <input type="hidden" name="nonce" value="{nonce}" />
    <label for="tag_name">Name</label>
    <input type="text" id="tag_name" name="tag_name" required />
    <label for="slug">Slug</label>
    <input type="text" id="slug" name="slug" />
    <label for="description">Description</label>
    <textarea id="description" name="description" rows="3"></textarea>
    <br />
    <button type="submit">Add New Category</button>
  </form>
</div>"#
    );
    Html(admin_layout("Categories", &user.user_login, &body)).into_response()
}

async fn create_tag_handler(
    State(state): State<AuthState>,
    headers: HeaderMap,
    Form(form): Form<NewTagForm>,
) -> impl IntoResponse {
    let Some((user, caps)) = extract_current_user(&state, &headers).await else {
        return Redirect::to("/wp-login.php").into_response();
    };
    if !caps.can("edit_posts") {
        return (StatusCode::FORBIDDEN, "Insufficient permissions").into_response();
    }
    if !state
        .sessions
        .verify_nonce(&form.nonce, user.id, "wp_admin_new_tag")
    {
        return (StatusCode::BAD_REQUEST, "Invalid security nonce").into_response();
    }

    let slug = if form.slug.trim().is_empty() {
        sanitize_title(&form.tag_name)
    } else {
        sanitize_title(&form.slug)
    };
    let _ = insert_term(
        &state.core.db,
        &form.tag_name,
        &slug,
        "category",
        &form.description,
    )
    .await;
    Redirect::to("/wp-admin/edit-tags.php").into_response()
}

async fn export_wxr_handler(
    State(state): State<AuthState>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let Some((_user, caps)) = extract_current_user(&state, &headers).await else {
        return Redirect::to("/wp-login.php").into_response();
    };
    if !caps.can("manage_options") {
        return (StatusCode::FORBIDDEN, "Insufficient permissions").into_response();
    }

    let blogname = state
        .core
        .options
        .get_option("blogname")
        .await
        .ok()
        .flatten()
        .unwrap_or_else(|| "WordPress".to_string());
    let posts = run_query(
        &state.core.db,
        WpQueryArgs {
            posts_per_page: 100,
            ..WpQueryArgs::default()
        },
    )
    .await
    .map(|r| r.posts)
    .unwrap_or_default();

    let mut items = String::new();
    for p in posts {
        items.push_str(&format!(
            "    <item>\n      <title>{}</title>\n      <wp:post_id>{}</wp:post_id>\n      <wp:post_type>{}</wp:post_type>\n      <wp:status>{}</wp:status>\n      <content:encoded><![CDATA[{}]]></content:encoded>\n    </item>\n",
            esc_html(&p.post_title),
            p.id,
            esc_html(&p.post_type),
            esc_html(&p.post_status),
            p.post_content
        ));
    }

    let wxr = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<rss version="2.0" xmlns:wp="http://wordpress.org/export/1.2/" xmlns:content="http://purl.org/rss/1.0/modules/content/">
  <channel>
    <title>{}</title>
    <wp:wxr_version>1.2</wp:wxr_version>
{items}  </channel>
</rss>"#,
        esc_html(&blogname)
    );

    (
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, "application/xml; charset=utf-8"),
            (
                header::CONTENT_DISPOSITION,
                "attachment; filename=\"wordpress-export.xml\"",
            ),
        ],
        wxr,
    )
        .into_response()
}

async fn admin_ajax_handler(
    State(state): State<AuthState>,
    Query(q): Query<AjaxQuery>,
) -> impl IntoResponse {
    let action = q.action.unwrap_or_default();
    if action == "heartbeat" {
        return (
            StatusCode::OK,
            Json(serde_json::json!({ "wp-auth-check": true, "server_time": "ok" })),
        )
            .into_response();
    }
    state
        .core
        .hooks
        .do_action(&format!("wp_ajax_{action}"), &[]);
    (
        StatusCode::OK,
        Json(serde_json::json!({ "success": true, "action": action })),
    )
        .into_response()
}

async fn themes_handler(State(state): State<AuthState>, headers: HeaderMap) -> impl IntoResponse {
    let Some((user, caps)) = extract_current_user(&state, &headers).await else {
        return Redirect::to("/wp-login.php").into_response();
    };
    if !caps.can("manage_options") {
        return (StatusCode::FORBIDDEN, "Insufficient permissions").into_response();
    }

    let body = r#"<div class="card"><h2>Active Theme</h2><p><strong>wp-rust Native HTML5 Theme</strong> (Active)</p></div>"#;
    Html(admin_layout("Themes", &user.user_login, body)).into_response()
}

async fn plugins_admin_handler(
    State(state): State<AuthState>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let Some((user, caps)) = extract_current_user(&state, &headers).await else {
        return Redirect::to("/wp-login.php").into_response();
    };
    if !caps.can("manage_options") {
        return (StatusCode::FORBIDDEN, "Insufficient permissions").into_response();
    }

    let mut mgr = PluginManager::new();
    mgr.register_plugin(HelloRustPlugin, &HookRegistry::new());
    let mut rows = String::new();
    for p in mgr.list() {
        rows.push_str(&format!(
            "<tr><td>{}</td><td>{}</td><td>{}</td><td>Active</td></tr>",
            esc_html(p.name),
            esc_html(p.version),
            esc_html(p.description)
        ));
    }
    let body = format!(
        "<table><thead><tr><th>Plugin</th><th>Version</th><th>Description</th><th>Status</th></tr></thead><tbody>{rows}</tbody></table>"
    );
    Html(admin_layout("Plugins", &user.user_login, &body)).into_response()
}

async fn nav_menus_admin_handler(
    State(state): State<AuthState>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let Some((user, caps)) = extract_current_user(&state, &headers).await else {
        return Redirect::to("/wp-login.php").into_response();
    };
    if !caps.can("manage_options") {
        return (StatusCode::FORBIDDEN, "Insufficient permissions").into_response();
    }

    let menus = get_nav_menus(&state.core.db).await.unwrap_or_default();
    let mut rows = String::new();
    for m in menus {
        rows.push_str(&format!(
            "<tr><td>{}</td><td>{}</td><td>{}</td></tr>",
            m.term_id,
            esc_html(&m.name),
            esc_html(&m.slug)
        ));
    }
    let body = if rows.is_empty() {
        "<div class=\"card\"><p>No navigation menus created yet.</p></div>".to_string()
    } else {
        format!("<table><thead><tr><th>ID</th><th>Name</th><th>Slug</th></tr></thead><tbody>{rows}</tbody></table>")
    };
    Html(admin_layout("Menus", &user.user_login, &body)).into_response()
}

async fn network_sites_handler(
    State(state): State<AuthState>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let Some((user, caps)) = extract_current_user(&state, &headers).await else {
        return Redirect::to("/wp-login.php").into_response();
    };
    if !caps.can("manage_options") {
        return (StatusCode::FORBIDDEN, "Insufficient permissions").into_response();
    }

    let sites = get_sites(&state.core.db).await.unwrap_or_default();
    let body = if sites.is_empty() {
        "<div class=\"card\"><p>Single-site installation (Multisite network not active).</p></div>"
            .to_string()
    } else {
        let mut rows = String::new();
        for s in sites {
            rows.push_str(&format!(
                "<tr><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>",
                s.blog_id,
                esc_html(&s.domain),
                esc_html(&s.path),
                s.public
            ));
        }
        format!("<table><thead><tr><th>Blog ID</th><th>Domain</th><th>Path</th><th>Public</th></tr></thead><tbody>{rows}</tbody></table>")
    };
    Html(admin_layout("Network Sites", &user.user_login, &body)).into_response()
}

#[derive(Deserialize)]
struct ReadingForm {
    nonce: String,
    posts_per_page: String,
}

#[derive(Deserialize)]
struct PermalinkForm {
    nonce: String,
    permalink_structure: String,
}

#[derive(Deserialize)]
struct PrivacyForm {
    email: String,
}

#[derive(Deserialize)]
struct LinkForm {
    nonce: String,
    link_name: String,
    link_url: String,
    link_description: String,
}

async fn options_reading_get(
    State(state): State<AuthState>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let Some((user, caps)) = extract_current_user(&state, &headers).await else {
        return Redirect::to("/wp-login.php").into_response();
    };
    if !caps.can("manage_options") {
        return (StatusCode::FORBIDDEN, "Insufficient permissions").into_response();
    }
    let ppp = state
        .core
        .options
        .get_option("posts_per_page")
        .await
        .ok()
        .flatten()
        .unwrap_or_else(|| "10".to_string());
    let nonce = state.sessions.create_nonce(user.id, "wp_admin_reading");
    let body = format!(
        r#"<div class="card"><form method="post" action="/wp-admin/options-reading.php">
  <input type="hidden" name="nonce" value="{nonce}" />
  <label for="posts_per_page">Blog pages show at most</label>
  <input type="text" id="posts_per_page" name="posts_per_page" value="{}" />
  <br /><button type="submit">Save Changes</button>
</form></div>"#,
        esc_attr(&ppp)
    );
    Html(admin_layout("Reading Settings", &user.user_login, &body)).into_response()
}

async fn options_reading_post(
    State(state): State<AuthState>,
    headers: HeaderMap,
    Form(form): Form<ReadingForm>,
) -> impl IntoResponse {
    let Some((user, caps)) = extract_current_user(&state, &headers).await else {
        return Redirect::to("/wp-login.php").into_response();
    };
    if !caps.can("manage_options") {
        return (StatusCode::FORBIDDEN, "Insufficient permissions").into_response();
    }
    if !state
        .sessions
        .verify_nonce(&form.nonce, user.id, "wp_admin_reading")
    {
        return (StatusCode::BAD_REQUEST, "Invalid security nonce").into_response();
    }
    let _ = state
        .core
        .options
        .update_option("posts_per_page", form.posts_per_page.trim())
        .await;
    Redirect::to("/wp-admin/options-reading.php").into_response()
}

async fn options_permalink_get(
    State(state): State<AuthState>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let Some((user, caps)) = extract_current_user(&state, &headers).await else {
        return Redirect::to("/wp-login.php").into_response();
    };
    if !caps.can("manage_options") {
        return (StatusCode::FORBIDDEN, "Insufficient permissions").into_response();
    }
    let structure = state
        .core
        .options
        .get_option("permalink_structure")
        .await
        .ok()
        .flatten()
        .unwrap_or_else(|| "/%postname%/".to_string());
    let nonce = state.sessions.create_nonce(user.id, "wp_admin_permalink");
    let body = format!(
        r#"<div class="card"><form method="post" action="/wp-admin/options-permalink.php">
  <input type="hidden" name="nonce" value="{nonce}" />
  <label for="permalink_structure">Permalink Structure</label>
  <input type="text" id="permalink_structure" name="permalink_structure" value="{}" />
  <br /><button type="submit">Save Changes</button>
</form></div>"#,
        esc_attr(&structure)
    );
    Html(admin_layout("Permalink Settings", &user.user_login, &body)).into_response()
}

async fn options_permalink_post(
    State(state): State<AuthState>,
    headers: HeaderMap,
    Form(form): Form<PermalinkForm>,
) -> impl IntoResponse {
    let Some((user, caps)) = extract_current_user(&state, &headers).await else {
        return Redirect::to("/wp-login.php").into_response();
    };
    if !caps.can("manage_options") {
        return (StatusCode::FORBIDDEN, "Insufficient permissions").into_response();
    }
    if !state
        .sessions
        .verify_nonce(&form.nonce, user.id, "wp_admin_permalink")
    {
        return (StatusCode::BAD_REQUEST, "Invalid security nonce").into_response();
    }
    let _ = state
        .core
        .options
        .update_option("permalink_structure", form.permalink_structure.trim())
        .await;
    Redirect::to("/wp-admin/options-permalink.php").into_response()
}

async fn privacy_export_get(
    State(state): State<AuthState>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let Some((user, caps)) = extract_current_user(&state, &headers).await else {
        return Redirect::to("/wp-login.php").into_response();
    };
    if !caps.can("manage_options") {
        return (StatusCode::FORBIDDEN, "Insufficient permissions").into_response();
    }
    let body = r#"<div class="card"><form method="post" action="/wp-admin/export-personal-data.php">
  <label for="email">User Email Address</label>
  <input type="text" id="email" name="email" required />
  <br /><button type="submit">Export Personal Data (JSON)</button>
</form></div>"#;
    Html(admin_layout("Export Personal Data", &user.user_login, body)).into_response()
}

async fn privacy_export_post(
    State(state): State<AuthState>,
    headers: HeaderMap,
    Form(form): Form<PrivacyForm>,
) -> impl IntoResponse {
    let Some((_user, caps)) = extract_current_user(&state, &headers).await else {
        return Redirect::to("/wp-login.php").into_response();
    };
    if !caps.can("manage_options") {
        return (StatusCode::FORBIDDEN, "Insufficient permissions").into_response();
    }
    match export_personal_data(&state.core.db, form.email.trim()).await {
        Ok(bundle) => (StatusCode::OK, Json(bundle)).into_response(),
        Err(err) => (StatusCode::INTERNAL_SERVER_ERROR, err.to_string()).into_response(),
    }
}

async fn links_get(State(state): State<AuthState>, headers: HeaderMap) -> impl IntoResponse {
    let Some((user, caps)) = extract_current_user(&state, &headers).await else {
        return Redirect::to("/wp-login.php").into_response();
    };
    if !caps.can("manage_options") {
        return (StatusCode::FORBIDDEN, "Insufficient permissions").into_response();
    }
    let links = get_bookmarks(&state.core.db).await.unwrap_or_default();
    let mut rows = String::new();
    for l in links {
        rows.push_str(&format!(
            "<tr><td>{}</td><td><a href=\"{}\">{}</a></td><td>{}</td></tr>",
            l.link_id,
            esc_attr(&l.link_url),
            esc_html(&l.link_name),
            esc_html(&l.link_description)
        ));
    }
    let nonce = state.sessions.create_nonce(user.id, "wp_admin_links");
    let body = format!(
        r#"<table><thead><tr><th>ID</th><th>Name</th><th>Description</th></tr></thead><tbody>{rows}</tbody></table>
<div class="card" style="margin-top:20px">
  <h3>Add Link</h3>
  <form method="post" action="/wp-admin/link-manager.php">
    <input type="hidden" name="nonce" value="{nonce}" />
    <label>Name</label><input type="text" name="link_name" required />
    <label>URL</label><input type="text" name="link_url" required />
    <label>Description</label><input type="text" name="link_description" />
    <br /><button type="submit">Add Link</button>
  </form>
</div>"#
    );
    Html(admin_layout("Links", &user.user_login, &body)).into_response()
}

async fn links_post(
    State(state): State<AuthState>,
    headers: HeaderMap,
    Form(form): Form<LinkForm>,
) -> impl IntoResponse {
    let Some((user, caps)) = extract_current_user(&state, &headers).await else {
        return Redirect::to("/wp-login.php").into_response();
    };
    if !caps.can("manage_options") {
        return (StatusCode::FORBIDDEN, "Insufficient permissions").into_response();
    }
    if !state
        .sessions
        .verify_nonce(&form.nonce, user.id, "wp_admin_links")
    {
        return (StatusCode::BAD_REQUEST, "Invalid security nonce").into_response();
    }
    let _ = insert_bookmark(
        &state.core.db,
        &form.link_name,
        &form.link_url,
        &form.link_description,
    )
    .await;
    Redirect::to("/wp-admin/link-manager.php").into_response()
}
