//! WordPress Login & Session HTTP Handlers (`wp-login.php`).

use std::path::PathBuf;

use axum::extract::{Query, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{Html, IntoResponse, Redirect};
use axum::routing::get;
use axum::{Form, Json, Router};
use serde::{Deserialize, Serialize};
use wp_core::user::{get_user_by_email, get_user_by_id, get_user_by_login, WpUser};
use wp_core::WpCore;
use wp_formatting::esc_html;

use crate::caps::UserCaps;
use crate::password::wp_check_password;
use crate::session::{SessionManager, SESSION_COOKIE_NAME};

#[derive(Clone)]
pub struct AuthState {
    pub core: WpCore,
    pub sessions: SessionManager,
    pub table_prefix: String,
    pub wp_root: PathBuf,
}

#[derive(Deserialize)]
pub struct LoginQuery {
    pub action: Option<String>,
}

#[derive(Deserialize)]
pub struct LoginForm {
    pub log: String,
    pub pwd: String,
    pub rememberme: Option<String>,
}

#[derive(Serialize)]
struct MeResponse {
    user: WpUser,
    roles: Vec<String>,
    capabilities: Vec<String>,
}

/// Build the authentication router (`/wp-login.php`, `/api/me`).
pub fn auth_router(state: AuthState) -> Router {
    Router::new()
        .route("/wp-login.php", get(login_get).post(login_post))
        .route("/api/me", get(me_handler))
        .with_state(state)
}

/// Extract the authenticated `(WpUser, UserCaps)` from the `Cookie` header.
pub async fn extract_current_user(
    state: &AuthState,
    headers: &HeaderMap,
) -> Option<(WpUser, UserCaps)> {
    let cookie_hdr = headers.get(header::COOKIE)?.to_str().ok()?;
    let token = cookie_hdr.split(';').find_map(|part| {
        let (k, v) = part.trim().split_once('=')?;
        if k == SESSION_COOKIE_NAME {
            Some(v.trim())
        } else {
            None
        }
    })?;

    let user_id = state.sessions.verify_session_token(token)?;
    let user = get_user_by_id(&state.core.db, user_id).await.ok().flatten()?;
    let caps = UserCaps::load_for_user(&state.core.db, &state.table_prefix, user.id).await;
    Some((user, caps))
}

async fn login_get(
    State(state): State<AuthState>,
    Query(query): Query<LoginQuery>,
) -> impl IntoResponse {
    if query.action.as_deref() == Some("logout") {
        let clear_cookie = format!(
            "{SESSION_COOKIE_NAME}=; HttpOnly; Path=/; Max-Age=0; SameSite=Lax"
        );
        return (
            StatusCode::OK,
            [(header::SET_COOKIE, clear_cookie)],
            Html(render_login_html(Some("You are now logged out."), false)),
        )
            .into_response();
    }

    let _ = &state;
    Html(render_login_html(None, false)).into_response()
}

async fn login_post(
    State(state): State<AuthState>,
    Form(form): Form<LoginForm>,
) -> impl IntoResponse {
    let login = form.log.trim();
    let user = if login.contains('@') {
        get_user_by_email(&state.core.db, login).await.ok().flatten()
    } else {
        get_user_by_login(&state.core.db, login).await.ok().flatten()
    };

    let Some(user) = user else {
        return (
            StatusCode::UNAUTHORIZED,
            Html(render_login_html(
                Some("Error: Invalid username or email."),
                true,
            )),
        )
            .into_response();
    };

    if !wp_check_password(&form.pwd, &user.user_pass) {
        return (
            StatusCode::UNAUTHORIZED,
            Html(render_login_html(
                Some("Error: The password you entered is incorrect."),
                true,
            )),
        )
            .into_response();
    }

    let ttl = if form.rememberme.is_some() {
        14 * 86_400
    } else {
        2 * 86_400
    };
    let token = state.sessions.create_session_token(user.id, ttl);
    let cookie = format!(
        "{SESSION_COOKIE_NAME}={token}; HttpOnly; Path=/; Max-Age={ttl}; SameSite=Lax"
    );

    (
        [(header::SET_COOKIE, cookie)],
        Redirect::to("/"),
    )
        .into_response()
}

async fn me_handler(State(state): State<AuthState>, headers: HeaderMap) -> impl IntoResponse {
    match extract_current_user(&state, &headers).await {
        Some((user, caps)) => {
            let mut capabilities: Vec<String> = caps.caps.into_iter().collect();
            capabilities.sort();
            (
                StatusCode::OK,
                Json(MeResponse {
                    user,
                    roles: caps.roles,
                    capabilities,
                }),
            )
                .into_response()
        }
        None => (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({ "error": "Not authenticated" })),
        )
            .into_response(),
    }
}

fn render_login_html(message: Option<&str>, is_error: bool) -> String {
    let notice = match message {
        Some(msg) => {
            let cls = if is_error { "error" } else { "message" };
            format!(r#"<div class="{cls}">{}</div>"#, esc_html(msg))
        }
        None => String::new(),
    };

    format!(
        r#"<!DOCTYPE html>
<html lang="en">
<head>
  <meta charset="utf-8" />
  <meta name="viewport" content="width=device-width, initial-scale=1" />
  <title>Log In &#8211; wp-rust</title>
  <style>
    body {{ font-family: system-ui, -apple-system, sans-serif; background: #f0f0f1; color: #1d2327; display: grid; place-items: center; min-height: 100vh; margin: 0; }}
    .login {{ width: 320px; background: #fff; padding: 24px; border: 1px solid #c3c4c7; box-shadow: 0 1px 3px #0001; }}
    h1 {{ font-size: 1.25rem; margin: 0 0 16px; text-align: center; }}
    label {{ display: block; font-size: .875rem; margin-bottom: 4px; }}
    input[type="text"], input[type="password"] {{ width: 100%; box-sizing: border-box; padding: 8px; margin-bottom: 14px; border: 1px solid #8c8f94; border-radius: 3px; }}
    button {{ width: 100%; padding: 9px; background: #2271b1; color: #fff; border: 0; border-radius: 3px; font-weight: 600; cursor: pointer; }}
    .message, .error {{ padding: 10px; margin-bottom: 14px; border-left: 4px solid #72aee6; background: #f0f6fc; font-size: .875rem; }}
    .error {{ border-left-color: #d63638; background: #fcf0f1; }}
  </style>
</head>
<body>
  <div class="login">
    <h1>wp-rust</h1>
    {notice}
    <form method="post" action="/wp-login.php">
      <label for="user_login">Username or Email Address</label>
      <input type="text" name="log" id="user_login" required />
      <label for="user_pass">Password</label>
      <input type="password" name="pwd" id="user_pass" required />
      <label><input type="checkbox" name="rememberme" value="forever" /> Remember Me</label>
      <button type="submit">Log In</button>
    </form>
  </div>
</body>
</html>"#
    )
}
