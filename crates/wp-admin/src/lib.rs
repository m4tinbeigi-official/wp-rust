//! WordPress Admin Dashboard (`wp-admin/{admin,index,edit,post-new,upload,users,options-general,edit-comments,install,site-health}.php`).

pub mod extra;
pub mod install;

use axum::extract::{Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{Html, IntoResponse, Redirect};
use axum::routing::get;
use axum::{Form, Router};
use serde::Deserialize;
use wp_auth::password::wp_hash_password;
use wp_auth::routes::{extract_current_user, AuthState};
use wp_core::comment::{delete_comment, get_comments, set_comment_status};
use wp_core::media::list_attachments;
use wp_core::post::{insert_post, NewPost};
use wp_core::query::{run_query, WpQueryArgs};
use wp_core::user::{create_user, list_users};
use wp_formatting::{esc_attr, esc_html, sanitize_title};

#[derive(Deserialize)]
struct NewPostForm {
    nonce: String,
    post_title: String,
    post_content: String,
    post_type: Option<String>,
    post_status: Option<String>,
}

#[derive(Deserialize)]
struct GeneralOptionsForm {
    nonce: String,
    blogname: String,
    blogdescription: String,
}

#[derive(Deserialize)]
struct NewUserForm {
    nonce: String,
    user_login: String,
    user_email: String,
    user_pass: String,
    role: String,
}

/// Build the `/wp-admin` router.
pub fn admin_router(state: AuthState) -> Router {
    Router::new()
        .route("/wp-admin", get(dashboard_handler))
        .route("/wp-admin/", get(dashboard_handler))
        .route("/wp-admin/index.php", get(dashboard_handler))
        .route("/wp-admin/edit.php", get(edit_posts_handler))
        .route(
            "/wp-admin/post-new.php",
            get(new_post_get).post(new_post_post),
        )
        .route("/wp-admin/upload.php", get(media_library_handler))
        .route(
            "/wp-admin/users.php",
            get(users_get).post(users_post),
        )
        .route(
            "/wp-admin/options-general.php",
            get(options_general_get).post(options_general_post),
        )
        .route("/wp-admin/edit-comments.php", get(edit_comments_handler))
        .merge(install::install_routes())
        .merge(extra::extra_admin_routes())
        .with_state(state)
}

fn admin_layout(title: &str, username: &str, body: &str) -> String {
    let t = esc_html(title);
    let u = esc_html(username);
    format!(
        r#"<!DOCTYPE html>
<html lang="en">
<head>
  <meta charset="utf-8" />
  <meta name="viewport" content="width=device-width, initial-scale=1" />
  <title>{t} &#8211; wp-rust Admin</title>
  <style>
    body {{ margin: 0; font-family: system-ui, -apple-system, sans-serif; background: #f0f0f1; color: #1d2327; display: flex; min-height: 100vh; }}
    nav {{ width: 210px; background: #1d2327; color: #fff; padding: 16px 0; flex-shrink: 0; }}
    nav h2 {{ font-size: 1rem; margin: 0 16px 16px; color: #72aee6; }}
    nav a {{ display: block; color: #f0f0f1; text-decoration: none; padding: 9px 16px; font-size: .9rem; }}
    nav a:hover {{ background: #2c3338; color: #72aee6; }}
    main {{ flex: 1; padding: 24px 32px; }}
    .topbar {{ display: flex; justify-content: space-between; align-items: center; margin-bottom: 20px; border-bottom: 1px solid #c3c4c7; padding-bottom: 10px; }}
    .card {{ background: #fff; border: 1px solid #c3c4c7; padding: 18px; margin-bottom: 18px; }}
    table {{ width: 100%; border-collapse: collapse; background: #fff; border: 1px solid #c3c4c7; }}
    th, td {{ text-align: left; padding: 10px 12px; border-bottom: 1px solid #e2e4e7; font-size: .9rem; }}
    label {{ display: block; font-weight: 600; margin: 10px 0 4px; }}
    input[type="text"], textarea, select {{ width: 100%; max-width: 560px; padding: 8px; border: 1px solid #8c8f94; border-radius: 3px; box-sizing: border-box; }}
    button {{ margin-top: 14px; padding: 9px 16px; background: #2271b1; color: #fff; border: 0; border-radius: 3px; font-weight: 600; cursor: pointer; }}
    .notice {{ padding: 10px 14px; background: #f0f6fc; border-left: 4px solid #2271b1; margin-bottom: 16px; }}
  </style>
</head>
<body>
  <nav>
    <h2>wp-rust Admin</h2>
    <a href="/wp-admin/index.php">Dashboard</a>
    <a href="/wp-admin/edit.php">Posts</a>
    <a href="/wp-admin/post-new.php">Add New Post</a>
    <a href="/wp-admin/upload.php">Media</a>
    <a href="/wp-admin/edit-comments.php">Comments</a>
    <a href="/wp-admin/users.php">Users</a>
    <a href="/wp-admin/options-general.php">General Settings</a>
    <a href="/">View Site</a>
    <a href="/wp-login.php?action=logout">Log Out</a>
  </nav>
  <main>
    <div class="topbar">
      <h1>{t}</h1>
      <span>Signed in as <strong>{u}</strong></span>
    </div>
    {body}
  </main>
</body>
</html>"#
    )
}

async fn dashboard_handler(State(state): State<AuthState>, headers: HeaderMap) -> impl IntoResponse {
    let Some((user, caps)) = extract_current_user(&state, &headers).await else {
        return Redirect::to("/wp-login.php").into_response();
    };
    if !caps.can("read") {
        return (StatusCode::FORBIDDEN, "Insufficient permissions").into_response();
    }

    let post_count = state.core.db.published_post_count().await.unwrap_or(0);
    let comments = get_comments(&state.core.db, None, false)
        .await
        .map(|c| c.len())
        .unwrap_or(0);
    let blogname = state
        .core
        .options
        .get_option("blogname")
        .await
        .ok()
        .flatten()
        .unwrap_or_else(|| "WordPress".to_string());

    let body = format!(
        r#"<div class="card">
  <h2>At a Glance — {site}</h2>
  <ul>
    <li><strong>Published Posts:</strong> {post_count}</li>
    <li><strong>Total Comments:</strong> {comments}</li>
    <li><strong>Your Roles:</strong> {roles}</li>
  </ul>
</div>"#,
        site = esc_html(&blogname),
        roles = esc_html(&caps.roles.join(", "))
    );
    Html(admin_layout("Dashboard", &user.user_login, &body)).into_response()
}

async fn edit_posts_handler(
    State(state): State<AuthState>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let Some((user, caps)) = extract_current_user(&state, &headers).await else {
        return Redirect::to("/wp-login.php").into_response();
    };
    if !caps.can("edit_posts") {
        return (StatusCode::FORBIDDEN, "Insufficient permissions").into_response();
    }

    let args = WpQueryArgs {
        posts_per_page: 50,
        ..WpQueryArgs::default()
    };
    let posts = run_query(&state.core.db, args)
        .await
        .map(|r| r.posts)
        .unwrap_or_default();

    let mut rows = String::new();
    for p in posts {
        rows.push_str(&format!(
            "<tr><td>{}</td><td><a href=\"/{}/\">{}</a></td><td>{}</td><td>{}</td></tr>",
            p.id,
            esc_attr(&p.post_name),
            esc_html(&p.post_title),
            esc_html(&p.post_status),
            esc_html(&p.post_date)
        ));
    }

    let body = format!(
        "<table><thead><tr><th>ID</th><th>Title</th><th>Status</th><th>Date</th></tr></thead><tbody>{rows}</tbody></table>"
    );
    Html(admin_layout("Posts", &user.user_login, &body)).into_response()
}

async fn new_post_get(State(state): State<AuthState>, headers: HeaderMap) -> impl IntoResponse {
    let Some((user, caps)) = extract_current_user(&state, &headers).await else {
        return Redirect::to("/wp-login.php").into_response();
    };
    if !caps.can("publish_posts") {
        return (StatusCode::FORBIDDEN, "Insufficient permissions").into_response();
    }

    let nonce = state.sessions.create_nonce(user.id, "wp_admin_new_post");
    let body = format!(
        r#"<div class="card">
  <form method="post" action="/wp-admin/post-new.php">
    <input type="hidden" name="nonce" value="{nonce}" />
    <label for="post_title">Title</label>
    <input type="text" id="post_title" name="post_title" required />
    <label for="post_content">Content (HTML or Gutenberg Blocks)</label>
    <textarea id="post_content" name="post_content" rows="8"></textarea>
    <label for="post_type">Type</label>
    <select id="post_type" name="post_type"><option value="post">Post</option><option value="page">Page</option></select>
    <label for="post_status">Status</label>
    <select id="post_status" name="post_status"><option value="publish">Publish</option><option value="draft">Draft</option></select>
    <br />
    <button type="submit">Publish</button>
  </form>
</div>"#
    );
    Html(admin_layout("Add New Post", &user.user_login, &body)).into_response()
}

async fn new_post_post(
    State(state): State<AuthState>,
    headers: HeaderMap,
    Form(form): Form<NewPostForm>,
) -> impl IntoResponse {
    let Some((user, caps)) = extract_current_user(&state, &headers).await else {
        return Redirect::to("/wp-login.php").into_response();
    };
    if !caps.can("publish_posts") {
        return (StatusCode::FORBIDDEN, "Insufficient permissions").into_response();
    }
    if !state
        .sessions
        .verify_nonce(&form.nonce, user.id, "wp_admin_new_post")
    {
        return (StatusCode::BAD_REQUEST, "Invalid security nonce").into_response();
    }

    let new_post = NewPost {
        post_author: user.id,
        post_title: form.post_title.clone(),
        post_content: form.post_content,
        post_excerpt: String::new(),
        post_status: form.post_status.unwrap_or_else(|| "publish".to_string()),
        post_type: form.post_type.unwrap_or_else(|| "post".to_string()),
        post_name: sanitize_title(&form.post_title),
        post_parent: 0,
    };

    match insert_post(&state.core.db, new_post).await {
        Ok(_) => Redirect::to("/wp-admin/edit.php").into_response(),
        Err(err) => (StatusCode::INTERNAL_SERVER_ERROR, err.to_string()).into_response(),
    }
}

async fn options_general_get(
    State(state): State<AuthState>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let Some((user, caps)) = extract_current_user(&state, &headers).await else {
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
        .unwrap_or_default();
    let blogdesc = state
        .core
        .options
        .get_option("blogdescription")
        .await
        .ok()
        .flatten()
        .unwrap_or_default();
    let nonce = state.sessions.create_nonce(user.id, "wp_admin_options");

    let body = render_options_form(&nonce, &blogname, &blogdesc, None);
    Html(admin_layout("General Settings", &user.user_login, &body)).into_response()
}

async fn options_general_post(
    State(state): State<AuthState>,
    headers: HeaderMap,
    Form(form): Form<GeneralOptionsForm>,
) -> impl IntoResponse {
    let Some((user, caps)) = extract_current_user(&state, &headers).await else {
        return Redirect::to("/wp-login.php").into_response();
    };
    if !caps.can("manage_options") {
        return (StatusCode::FORBIDDEN, "Insufficient permissions").into_response();
    }
    if !state
        .sessions
        .verify_nonce(&form.nonce, user.id, "wp_admin_options")
    {
        return (StatusCode::BAD_REQUEST, "Invalid security nonce").into_response();
    }

    let _ = state
        .core
        .options
        .update_option("blogname", &form.blogname)
        .await;
    let _ = state
        .core
        .options
        .update_option("blogdescription", &form.blogdescription)
        .await;

    let nonce = state.sessions.create_nonce(user.id, "wp_admin_options");
    let body = render_options_form(
        &nonce,
        &form.blogname,
        &form.blogdescription,
        Some("Settings saved."),
    );
    Html(admin_layout("General Settings", &user.user_login, &body)).into_response()
}

fn render_options_form(
    nonce: &str,
    blogname: &str,
    blogdesc: &str,
    notice: Option<&str>,
) -> String {
    let alert = notice
        .map(|m| format!(r#"<div class="notice">{}</div>"#, esc_html(m)))
        .unwrap_or_default();
    format!(
        r#"{alert}<div class="card">
  <form method="post" action="/wp-admin/options-general.php">
    <input type="hidden" name="nonce" value="{nonce}" />
    <label for="blogname">Site Title</label>
    <input type="text" id="blogname" name="blogname" value="{}" />
    <label for="blogdescription">Tagline</label>
    <input type="text" id="blogdescription" name="blogdescription" value="{}" />
    <br />
    <button type="submit">Save Changes</button>
  </form>
</div>"#,
        esc_attr(blogname),
        esc_attr(blogdesc)
    )
}

#[derive(Deserialize)]
struct CommentActionQuery {
    action: Option<String>,
    c: Option<i64>,
}

async fn edit_comments_handler(
    State(state): State<AuthState>,
    headers: HeaderMap,
    Query(q): Query<CommentActionQuery>,
) -> impl IntoResponse {
    let Some((user, caps)) = extract_current_user(&state, &headers).await else {
        return Redirect::to("/wp-login.php").into_response();
    };
    if !caps.can("moderate_comments") {
        return (StatusCode::FORBIDDEN, "Insufficient permissions").into_response();
    }

    if let (Some(action), Some(cid)) = (q.action.as_deref(), q.c) {
        match action {
            "approve" => {
                let _ = set_comment_status(&state.core.db, cid, "1").await;
            }
            "unapprove" => {
                let _ = set_comment_status(&state.core.db, cid, "0").await;
            }
            "delete" => {
                let _ = delete_comment(&state.core.db, cid).await;
            }
            _ => {}
        }
        return Redirect::to("/wp-admin/edit-comments.php").into_response();
    }

    let comments = get_comments(&state.core.db, None, false)
        .await
        .unwrap_or_default();
    let mut rows = String::new();
    for c in comments {
        rows.push_str(&format!(
            "<tr><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>\
             <a href=\"/wp-admin/edit-comments.php?action=approve&c={}\">Approve</a> | \
             <a href=\"/wp-admin/edit-comments.php?action=unapprove&c={}\">Unapprove</a> | \
             <a href=\"/wp-admin/edit-comments.php?action=delete&c={}\">Delete</a></td></tr>",
            c.comment_id,
            esc_html(&c.comment_author),
            esc_html(&c.comment_content),
            esc_html(&c.comment_approved),
            c.comment_id,
            c.comment_id,
            c.comment_id
        ));
    }

    let body = format!(
        "<table><thead><tr><th>ID</th><th>Author</th><th>Comment</th><th>Approved</th><th>Actions</th></tr></thead><tbody>{rows}</tbody></table>"
    );
    Html(admin_layout("Comments", &user.user_login, &body)).into_response()
}

async fn media_library_handler(
    State(state): State<AuthState>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let Some((user, caps)) = extract_current_user(&state, &headers).await else {
        return Redirect::to("/wp-login.php").into_response();
    };
    if !caps.can("upload_files") {
        return (StatusCode::FORBIDDEN, "Insufficient permissions").into_response();
    }

    let items = list_attachments(&state.core.db, 50).await.unwrap_or_default();
    let mut rows = String::new();
    for m in items {
        rows.push_str(&format!(
            "<tr><td>{}</td><td><a href=\"{}\">{}</a></td><td>{}</td><td>{}</td></tr>",
            m.id,
            esc_attr(&m.guid),
            esc_html(&m.post_title),
            esc_html(&m.post_mime_type),
            esc_html(&m.post_date)
        ));
    }
    let body = format!(
        "<table><thead><tr><th>ID</th><th>File</th><th>MIME</th><th>Date</th></tr></thead><tbody>{rows}</tbody></table>"
    );
    Html(admin_layout("Media Library", &user.user_login, &body)).into_response()
}

async fn users_get(State(state): State<AuthState>, headers: HeaderMap) -> impl IntoResponse {
    let Some((user, caps)) = extract_current_user(&state, &headers).await else {
        return Redirect::to("/wp-login.php").into_response();
    };
    if !caps.can("list_users") {
        return (StatusCode::FORBIDDEN, "Insufficient permissions").into_response();
    }

    let users = list_users(&state.core.db, 50).await.unwrap_or_default();
    let mut rows = String::new();
    for u in users {
        rows.push_str(&format!(
            "<tr><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>",
            u.id,
            esc_html(&u.user_login),
            esc_html(&u.display_name),
            esc_html(&u.user_email)
        ));
    }
    let nonce = state.sessions.create_nonce(user.id, "wp_admin_new_user");
    let body = format!(
        r#"<table><thead><tr><th>ID</th><th>Username</th><th>Name</th><th>Email</th></tr></thead><tbody>{rows}</tbody></table>
<div class="card" style="margin-top:20px">
  <h3>Add New User</h3>
  <form method="post" action="/wp-admin/users.php">
    <input type="hidden" name="nonce" value="{nonce}" />
    <label for="user_login">Username</label>
    <input type="text" id="user_login" name="user_login" required />
    <label for="user_email">Email</label>
    <input type="text" id="user_email" name="user_email" required />
    <label for="user_pass">Password</label>
    <input type="text" id="user_pass" name="user_pass" required />
    <label for="role">Role</label>
    <select id="role" name="role">
      <option value="subscriber">Subscriber</option>
      <option value="contributor">Contributor</option>
      <option value="author">Author</option>
      <option value="editor">Editor</option>
      <option value="administrator">Administrator</option>
    </select>
    <br />
    <button type="submit">Add User</button>
  </form>
</div>"#
    );
    Html(admin_layout("Users", &user.user_login, &body)).into_response()
}

async fn users_post(
    State(state): State<AuthState>,
    headers: HeaderMap,
    Form(form): Form<NewUserForm>,
) -> impl IntoResponse {
    let Some((user, caps)) = extract_current_user(&state, &headers).await else {
        return Redirect::to("/wp-login.php").into_response();
    };
    if !caps.can("edit_users") {
        return (StatusCode::FORBIDDEN, "Insufficient permissions").into_response();
    }
    if !state
        .sessions
        .verify_nonce(&form.nonce, user.id, "wp_admin_new_user")
    {
        return (StatusCode::BAD_REQUEST, "Invalid security nonce").into_response();
    }

    let hash = wp_hash_password(&form.user_pass);
    match create_user(
        &state.core.db,
        &state.table_prefix,
        &form.user_login,
        &form.user_email,
        &hash,
        &form.user_login,
        &form.role,
    )
    .await
    {
        Ok(_) => Redirect::to("/wp-admin/users.php").into_response(),
        Err(err) => (StatusCode::INTERNAL_SERVER_ERROR, err.to_string()).into_response(),
    }
}
