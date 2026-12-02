//! WordPress REST API (`wp-includes/rest-api.php` and `wp/v2` endpoints).

use axum::body::Bytes;
use axum::extract::{Path, Query, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::IntoResponse;
use axum::routing::get;
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use wp_auth::routes::{extract_current_user, AuthState};
use wp_core::comment::{get_comments, insert_comment, NewComment};
use wp_core::media::{insert_attachment, list_attachments};
use wp_core::nav_menu::{get_nav_menu_items, get_nav_menus};
use wp_core::post::{delete_post, get_post, insert_post, update_post, NewPost, WpPost};
use wp_core::query::{run_query, WpQueryArgs};
use wp_core::revision::{get_post_revisions, save_post_revision};
use wp_core::taxonomy::get_terms;
use wp_core::user::list_users;
use wp_formatting::blocks::do_blocks;
use wp_formatting::kses::wp_kses_post;
use wp_formatting::{sanitize_title, wpautop};

/// Standard WordPress REST `RenderedField` (`{ "rendered": "..." }`).
#[derive(Serialize)]
struct RenderedField {
    rendered: String,
}

/// Standard WordPress REST Post response (`/wp-json/wp/v2/posts`).
#[derive(Serialize)]
struct RestPost {
    id: i64,
    date: String,
    date_gmt: String,
    modified: String,
    modified_gmt: String,
    slug: String,
    status: String,
    #[serde(rename = "type")]
    post_type: String,
    title: RenderedField,
    content: RenderedField,
    excerpt: RenderedField,
    author: i64,
    comment_status: String,
}

impl From<WpPost> for RestPost {
    fn from(p: WpPost) -> Self {
        let rendered_content = wp_kses_post(&wpautop(&do_blocks(&p.post_content)));
        Self {
            id: p.id,
            date: p.post_date,
            date_gmt: p.post_date_gmt,
            modified: p.post_modified,
            modified_gmt: p.post_modified_gmt,
            slug: p.post_name,
            status: p.post_status,
            post_type: p.post_type,
            title: RenderedField {
                rendered: p.post_title,
            },
            content: RenderedField {
                rendered: rendered_content,
            },
            excerpt: RenderedField {
                rendered: p.post_excerpt,
            },
            author: p.post_author,
            comment_status: p.comment_status,
        }
    }
}

#[derive(Deserialize)]
struct PostsQuery {
    per_page: Option<i64>,
    page: Option<i64>,
    search: Option<String>,
}

#[derive(Deserialize)]
struct CreatePostBody {
    title: String,
    content: Option<String>,
    excerpt: Option<String>,
    status: Option<String>,
    slug: Option<String>,
}

#[derive(Deserialize)]
struct CommentsQuery {
    post: Option<i64>,
}

#[derive(Deserialize)]
struct CreateCommentBody {
    post: i64,
    author_name: Option<String>,
    author_email: Option<String>,
    content: String,
    parent: Option<i64>,
}

/// Build the WordPress REST API router (`/wp-json/...`).
pub fn rest_router(state: AuthState) -> Router {
    Router::new()
        .route("/wp-json/", get(rest_index))
        .route("/wp-json", get(rest_index))
        .route("/wp-json/wp/v2/posts", get(list_posts).post(create_post))
        .route(
            "/wp-json/wp/v2/posts/{id}",
            get(get_single_post)
                .post(update_single_post)
                .put(update_single_post)
                .delete(remove_post),
        )
        .route("/wp-json/wp/v2/posts/{id}/revisions", get(list_revisions))
        .route("/wp-json/wp/v2/pages", get(list_pages))
        .route("/wp-json/wp/v2/pages/{id}", get(get_single_post))
        .route("/wp-json/wp/v2/categories", get(list_categories))
        .route("/wp-json/wp/v2/tags", get(list_tags))
        .route("/wp-json/wp/v2/menus", get(list_menus))
        .route("/wp-json/wp/v2/menus/{id}/items", get(list_menu_items))
        .route("/wp-json/wp/v2/media", get(list_media).post(upload_media))
        .route("/wp-json/wp/v2/users", get(list_rest_users))
        .route(
            "/wp-json/wp/v2/comments",
            get(list_comments).post(create_comment),
        )
        .route(
            "/wp-json/wp/v2/settings",
            get(get_settings).post(update_settings),
        )
        .with_state(state)
}

async fn rest_index(State(state): State<AuthState>) -> impl IntoResponse {
    let name = state
        .core
        .options
        .get_option("blogname")
        .await
        .ok()
        .flatten()
        .unwrap_or_else(|| "WordPress".to_string());
    let description = state
        .core
        .options
        .get_option("blogdescription")
        .await
        .ok()
        .flatten()
        .unwrap_or_default();
    let url = state
        .core
        .options
        .get_option("siteurl")
        .await
        .ok()
        .flatten()
        .unwrap_or_default();

    Json(serde_json::json!({
        "name": name,
        "description": description,
        "url": url,
        "namespaces": ["wp/v2"],
        "routes": [
            "/wp/v2/posts",
            "/wp/v2/posts/{id}/revisions",
            "/wp/v2/pages",
            "/wp/v2/categories",
            "/wp/v2/tags",
            "/wp/v2/menus",
            "/wp/v2/media",
            "/wp/v2/users",
            "/wp/v2/comments",
            "/wp/v2/settings"
        ]
    }))
}

async fn list_posts(
    State(state): State<AuthState>,
    Query(q): Query<PostsQuery>,
) -> impl IntoResponse {
    list_by_type(&state, "post", q).await
}

async fn list_pages(
    State(state): State<AuthState>,
    Query(q): Query<PostsQuery>,
) -> impl IntoResponse {
    list_by_type(&state, "page", q).await
}

async fn list_by_type(state: &AuthState, post_type: &str, q: PostsQuery) -> impl IntoResponse {
    let args = WpQueryArgs {
        post_type: post_type.to_string(),
        posts_per_page: q.per_page.unwrap_or(10),
        paged: q.page.unwrap_or(1),
        search: q.search,
        ..WpQueryArgs::default()
    };
    match run_query(&state.core.db, args).await {
        Ok(res) => {
            let items: Vec<RestPost> = res.posts.into_iter().map(RestPost::from).collect();
            (StatusCode::OK, Json(items)).into_response()
        }
        Err(err) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "code": "rest_error", "message": err.to_string() })),
        )
            .into_response(),
    }
}

async fn get_single_post(
    State(state): State<AuthState>,
    Path(id): Path<i64>,
) -> impl IntoResponse {
    match get_post(&state.core.db, id).await {
        Ok(Some(p)) if p.post_status == "publish" => {
            (StatusCode::OK, Json(RestPost::from(p))).into_response()
        }
        Ok(_) => (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "code": "rest_post_invalid_id", "message": "Invalid post ID." })),
        )
            .into_response(),
        Err(err) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "code": "rest_error", "message": err.to_string() })),
        )
            .into_response(),
    }
}

async fn create_post(
    State(state): State<AuthState>,
    headers: HeaderMap,
    Json(body): Json<CreatePostBody>,
) -> impl IntoResponse {
    let Some((user, caps)) = extract_current_user(&state, &headers).await else {
        return (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({ "code": "rest_not_logged_in", "message": "You are not currently logged in." })),
        )
            .into_response();
    };
    if !caps.can("publish_posts") {
        return (
            StatusCode::FORBIDDEN,
            Json(serde_json::json!({ "code": "rest_cannot_create", "message": "Sorry, you are not allowed to create posts." })),
        )
            .into_response();
    }

    let slug = body
        .slug
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| sanitize_title(&body.title));
    let new_post = NewPost {
        post_author: user.id,
        post_title: body.title,
        post_content: body.content.unwrap_or_default(),
        post_excerpt: body.excerpt.unwrap_or_default(),
        post_status: body.status.unwrap_or_else(|| "publish".to_string()),
        post_type: "post".to_string(),
        post_name: slug,
        post_parent: 0,
    };

    match insert_post(&state.core.db, new_post).await {
        Ok(id) => match get_post(&state.core.db, id).await {
            Ok(Some(p)) => (StatusCode::CREATED, Json(RestPost::from(p))).into_response(),
            _ => (StatusCode::CREATED, Json(serde_json::json!({ "id": id }))).into_response(),
        },
        Err(err) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "code": "rest_error", "message": err.to_string() })),
        )
            .into_response(),
    }
}

async fn update_single_post(
    State(state): State<AuthState>,
    headers: HeaderMap,
    Path(id): Path<i64>,
    Json(body): Json<CreatePostBody>,
) -> impl IntoResponse {
    let Some((_user, caps)) = extract_current_user(&state, &headers).await else {
        return (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({ "code": "rest_not_logged_in" })),
        )
            .into_response();
    };
    if !caps.can("edit_posts") {
        return (
            StatusCode::FORBIDDEN,
            Json(serde_json::json!({ "code": "rest_cannot_edit" })),
        )
            .into_response();
    }

    let Ok(Some(existing)) = get_post(&state.core.db, id).await else {
        return (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "code": "rest_post_invalid_id" })),
        )
            .into_response();
    };
    let _ = save_post_revision(&state.core.db, &existing).await;

    let content = body.content.unwrap_or(existing.post_content);
    let status = body.status.unwrap_or(existing.post_status);
    match update_post(&state.core.db, id, &body.title, &content, &status).await {
        Ok(true) => match get_post(&state.core.db, id).await {
            Ok(Some(p)) => (StatusCode::OK, Json(RestPost::from(p))).into_response(),
            _ => (StatusCode::OK, Json(serde_json::json!({ "id": id }))).into_response(),
        },
        Ok(false) => (StatusCode::NOT_FOUND, Json(serde_json::json!({ "code": "rest_post_invalid_id" }))).into_response(),
        Err(err) => (StatusCode::INTERNAL_SERVER_ERROR, err.to_string()).into_response(),
    }
}

async fn remove_post(
    State(state): State<AuthState>,
    headers: HeaderMap,
    Path(id): Path<i64>,
) -> impl IntoResponse {
    let Some((_user, caps)) = extract_current_user(&state, &headers).await else {
        return (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({ "code": "rest_not_logged_in", "message": "Authentication required." })),
        )
            .into_response();
    };
    if !caps.can("delete_posts") {
        return (
            StatusCode::FORBIDDEN,
            Json(serde_json::json!({ "code": "rest_cannot_delete", "message": "Forbidden." })),
        )
            .into_response();
    }

    match delete_post(&state.core.db, id).await {
        Ok(true) => (StatusCode::OK, Json(serde_json::json!({ "deleted": true, "id": id }))).into_response(),
        Ok(false) => (StatusCode::NOT_FOUND, Json(serde_json::json!({ "code": "rest_post_invalid_id" }))).into_response(),
        Err(err) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "message": err.to_string() }))).into_response(),
    }
}

async fn list_categories(State(state): State<AuthState>) -> impl IntoResponse {
    match get_terms(&state.core.db, "category").await {
        Ok(terms) => (StatusCode::OK, Json(terms)).into_response(),
        Err(err) => (StatusCode::INTERNAL_SERVER_ERROR, err.to_string()).into_response(),
    }
}

async fn list_tags(State(state): State<AuthState>) -> impl IntoResponse {
    match get_terms(&state.core.db, "post_tag").await {
        Ok(terms) => (StatusCode::OK, Json(terms)).into_response(),
        Err(err) => (StatusCode::INTERNAL_SERVER_ERROR, err.to_string()).into_response(),
    }
}

async fn list_comments(
    State(state): State<AuthState>,
    Query(q): Query<CommentsQuery>,
) -> impl IntoResponse {
    match get_comments(&state.core.db, q.post, true).await {
        Ok(comments) => (StatusCode::OK, Json(comments)).into_response(),
        Err(err) => (StatusCode::INTERNAL_SERVER_ERROR, err.to_string()).into_response(),
    }
}

async fn create_comment(
    State(state): State<AuthState>,
    headers: HeaderMap,
    Json(body): Json<CreateCommentBody>,
) -> impl IntoResponse {
    let current = extract_current_user(&state, &headers).await;
    let (user_id, author, author_email, approved) = match current {
        Some((user, _)) => (user.id, user.display_name, user.user_email, true),
        None => (
            0,
            body.author_name.unwrap_or_else(|| "Anonymous".to_string()),
            body.author_email.unwrap_or_default(),
            false,
        ),
    };

    let comment = NewComment {
        post_id: body.post,
        author,
        author_email,
        author_url: String::new(),
        content: wp_kses_post(&body.content),
        approved,
        parent: body.parent.unwrap_or(0),
        user_id,
    };

    match insert_comment(&state.core.db, comment).await {
        Ok(id) => (
            StatusCode::CREATED,
            Json(serde_json::json!({ "id": id, "approved": approved })),
        )
            .into_response(),
        Err(err) => (StatusCode::INTERNAL_SERVER_ERROR, err.to_string()).into_response(),
    }
}

async fn get_settings(State(state): State<AuthState>, headers: HeaderMap) -> impl IntoResponse {
    let Some((_user, caps)) = extract_current_user(&state, &headers).await else {
        return (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({ "code": "rest_not_logged_in" })),
        )
            .into_response();
    };
    if !caps.can("manage_options") {
        return (
            StatusCode::FORBIDDEN,
            Json(serde_json::json!({ "code": "rest_forbidden" })),
        )
            .into_response();
    }

    let title = state.core.options.get_option("blogname").await.ok().flatten();
    let description = state
        .core
        .options
        .get_option("blogdescription")
        .await
        .ok()
        .flatten();
    let url = state.core.options.get_option("siteurl").await.ok().flatten();
    let posts_per_page = state
        .core
        .options
        .get_option("posts_per_page")
        .await
        .ok()
        .flatten()
        .and_then(|v| v.parse::<i64>().ok())
        .unwrap_or(10);

    (
        StatusCode::OK,
        Json(serde_json::json!({
            "title": title,
            "description": description,
            "url": url,
            "posts_per_page": posts_per_page,
        })),
    )
        .into_response()
}

#[derive(Deserialize)]
struct UpdateSettingsBody {
    title: Option<String>,
    description: Option<String>,
}

async fn update_settings(
    State(state): State<AuthState>,
    headers: HeaderMap,
    Json(body): Json<UpdateSettingsBody>,
) -> impl IntoResponse {
    let Some((_user, caps)) = extract_current_user(&state, &headers).await else {
        return (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({ "code": "rest_not_logged_in" })),
        )
            .into_response();
    };
    if !caps.can("manage_options") {
        return (
            StatusCode::FORBIDDEN,
            Json(serde_json::json!({ "code": "rest_forbidden" })),
        )
            .into_response();
    }

    if let Some(ref title) = body.title {
        let _ = state.core.options.update_option("blogname", title).await;
    }
    if let Some(ref desc) = body.description {
        let _ = state
            .core
            .options
            .update_option("blogdescription", desc)
            .await;
    }
    get_settings(State(state), headers).await.into_response()
}

async fn list_revisions(
    State(state): State<AuthState>,
    headers: HeaderMap,
    Path(id): Path<i64>,
) -> impl IntoResponse {
    let Some((_user, caps)) = extract_current_user(&state, &headers).await else {
        return (StatusCode::UNAUTHORIZED, Json(serde_json::json!({ "code": "rest_not_logged_in" }))).into_response();
    };
    if !caps.can("edit_posts") {
        return (StatusCode::FORBIDDEN, Json(serde_json::json!({ "code": "rest_forbidden" }))).into_response();
    }
    match get_post_revisions(&state.core.db, id).await {
        Ok(revs) => {
            let items: Vec<RestPost> = revs.into_iter().map(RestPost::from).collect();
            (StatusCode::OK, Json(items)).into_response()
        }
        Err(err) => (StatusCode::INTERNAL_SERVER_ERROR, err.to_string()).into_response(),
    }
}

async fn list_menus(State(state): State<AuthState>) -> impl IntoResponse {
    match get_nav_menus(&state.core.db).await {
        Ok(menus) => (StatusCode::OK, Json(menus)).into_response(),
        Err(err) => (StatusCode::INTERNAL_SERVER_ERROR, err.to_string()).into_response(),
    }
}

async fn list_menu_items(
    State(state): State<AuthState>,
    Path(id): Path<i64>,
) -> impl IntoResponse {
    match get_nav_menu_items(&state.core.db, id).await {
        Ok(items) => (StatusCode::OK, Json(items)).into_response(),
        Err(err) => (StatusCode::INTERNAL_SERVER_ERROR, err.to_string()).into_response(),
    }
}

async fn list_media(State(state): State<AuthState>) -> impl IntoResponse {
    match list_attachments(&state.core.db, 50).await {
        Ok(items) => {
            let rest: Vec<RestPost> = items.into_iter().map(RestPost::from).collect();
            (StatusCode::OK, Json(rest)).into_response()
        }
        Err(err) => (StatusCode::INTERNAL_SERVER_ERROR, err.to_string()).into_response(),
    }
}

#[derive(Deserialize)]
struct UploadQuery {
    filename: Option<String>,
}

async fn upload_media(
    State(state): State<AuthState>,
    headers: HeaderMap,
    Query(q): Query<UploadQuery>,
    body: Bytes,
) -> impl IntoResponse {
    let Some((user, caps)) = extract_current_user(&state, &headers).await else {
        return (StatusCode::UNAUTHORIZED, Json(serde_json::json!({ "code": "rest_not_logged_in" }))).into_response();
    };
    if !caps.can("upload_files") {
        return (StatusCode::FORBIDDEN, Json(serde_json::json!({ "code": "rest_cannot_upload" }))).into_response();
    }

    let filename = q
        .filename
        .or_else(|| {
            headers
                .get("x-filename")
                .and_then(|v| v.to_str().ok())
                .map(str::to_string)
        })
        .unwrap_or_else(|| "upload.bin".to_string());
    let mime = headers
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("application/octet-stream");

    match insert_attachment(
        &state.core.db,
        &state.wp_root,
        user.id,
        &filename,
        mime,
        &body,
    )
    .await
    {
        Ok((id, guid)) => (
            StatusCode::CREATED,
            Json(serde_json::json!({ "id": id, "source_url": guid })),
        )
            .into_response(),
        Err(err) => (StatusCode::INTERNAL_SERVER_ERROR, err.to_string()).into_response(),
    }
}

async fn list_rest_users(State(state): State<AuthState>) -> impl IntoResponse {
    match list_users(&state.core.db, 50).await {
        Ok(users) => (StatusCode::OK, Json(users)).into_response(),
        Err(err) => (StatusCode::INTERNAL_SERVER_ERROR, err.to_string()).into_response(),
    }
}
