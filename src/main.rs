//! WordPress Rust HTTP server entrypoint (Phase 0 + 1 + 2: Core, Formatting, Theme & Permalinks).

use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;

use axum::extract::{Path, Query, State};
use axum::http::{header, StatusCode, Uri};
use axum::response::{Html, IntoResponse, Redirect};
use axum::routing::{get, post};
use axum::{Form, Json, Router};
use serde::{Deserialize, Serialize};
use tracing_subscriber::EnvFilter;
use wp_admin::admin_router;
use wp_auth::routes::{auth_router, AuthState};
use wp_auth::session::SessionManager;
use wp_config::WpConfig;
use wp_core::comment::{get_comments, insert_comment, NewComment};
use wp_core::post::{get_post, get_post_by_name, WpPost};
use wp_core::query::{query_posts_by_term, run_query, WpQueryArgs};
use wp_core::taxonomy::{get_object_terms, get_terms, WpTerm};
use wp_core::WpCore;
use wp_cron::WpCron;
use wp_db::WpDb;
use wp_formatting::shortcodes::ShortcodeRegistry;
use wp_hooks::plugins::{HelloRustPlugin, PluginManager};
use wp_hooks::HookRegistry;
use wp_rest::rest_router;
use wp_theme::feeds::{render_rss2, render_sitemap};
use wp_theme::rewrite::{match_permalink, RouteMatch};
use wp_theme::templates::{render_404, render_archive, render_single, SiteContext};

#[derive(Clone)]
struct AppState {
    config: Arc<WpConfig>,
    core: WpCore,
    shortcodes: ShortcodeRegistry,
    plugins: PluginManager,
}

#[derive(Serialize)]
struct SiteSummary {
    engine: &'static str,
    wp_version: String,
    blogname: Option<String>,
    siteurl: Option<String>,
    published_posts: i64,
}

#[derive(Serialize)]
struct HealthResponse {
    status: &'static str,
    db: &'static str,
}

#[derive(Serialize)]
struct PostDetail {
    post: WpPost,
    categories: Vec<WpTerm>,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();

    let wp_root = resolve_wp_root();
    let config = WpConfig::from_wp_root(&wp_root)?;
    tracing::info!(
        wp_version = %config.wp_version,
        wp_root = %config.abspath.display(),
        "Loaded WordPress configuration"
    );

    let db = WpDb::connect(&config).await?;
    let hooks = HookRegistry::new();
    let core = WpCore::init(db, hooks).await?;
    core.hooks.do_action("init", &[]);
    tracing::info!("Initialized WpCore and preloaded autoload options");

    let cron = WpCron::new();
    cron.spawn_background_loop(core.clone(), 60);
    tracing::info!("Started wp-cron background scheduler");

    let auth_state = AuthState {
        core: core.clone(),
        sessions: SessionManager::new(
            std::env::var("WP_AUTH_SECRET")
                .unwrap_or_else(|_| "wp-rust-session-secret".to_string())
                .into_bytes(),
        ),
        table_prefix: config.table_prefix.clone(),
        wp_root: config.abspath.clone(),
    };

    let mut plugins = PluginManager::new();
    plugins.register_plugin(HelloRustPlugin, &core.hooks);

    let state = AppState {
        config: Arc::new(config),
        core,
        shortcodes: ShortcodeRegistry::new(),
        plugins,
    };

    let app = Router::new()
        .route("/health", get(health_handler))
        .route("/robots.txt", get(robots_handler))
        .route("/xmlrpc.php", post(xmlrpc_handler))
        .route("/wp-comments-post.php", post(comments_post_handler))
        .route("/api/status", get(status_handler))
        .route("/api/plugins", get(plugins_handler))
        .route("/api/posts", get(posts_handler))
        .route("/api/posts/{id}", get(post_detail_handler))
        .route("/api/terms/{taxonomy}", get(terms_handler))
        .route("/wp-content/uploads/{*path}", get(uploads_handler))
        .fallback(get(frontend_handler))
        .with_state(state)
        .merge(auth_router(auth_state.clone()))
        .merge(rest_router(auth_state.clone()))
        .merge(admin_router(auth_state));

    let port: u16 = std::env::var("PORT")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(8088);
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    tracing::info!(%addr, "wp-server listening");

    let listener = tokio::net::TcpListener::bind(addr).await?;
    axum::serve(listener, app).await?;
    Ok(())
}

fn resolve_wp_root() -> PathBuf {
    if let Ok(env_root) = std::env::var("WP_ROOT") {
        return PathBuf::from(env_root);
    }
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    if cwd.join("wp-config.php").exists() {
        cwd
    } else {
        cwd.parent().map(PathBuf::from).unwrap_or(cwd)
    }
}

async fn load_site_strings(core: &WpCore) -> (String, String, String) {
    let blogname = core
        .options
        .get_option("blogname")
        .await
        .ok()
        .flatten()
        .unwrap_or_else(|| "WordPress".to_string());
    let blogdescription = core
        .options
        .get_option("blogdescription")
        .await
        .ok()
        .flatten()
        .unwrap_or_default();
    let siteurl = core
        .options
        .get_option("siteurl")
        .await
        .ok()
        .flatten()
        .unwrap_or_else(|| "http://127.0.0.1:8088".to_string());
    (blogname, blogdescription, siteurl)
}

#[derive(Deserialize)]
struct FrontendSearch {
    s: Option<String>,
}

async fn frontend_handler(
    State(state): State<AppState>,
    Query(search): Query<FrontendSearch>,
    uri: Uri,
) -> impl IntoResponse {
    let (blogname, blogdescription, siteurl) = load_site_strings(&state.core).await;
    let site = SiteContext {
        blogname: &blogname,
        blogdescription: &blogdescription,
        siteurl: &siteurl,
    };

    if let Some(ref q) = search.s {
        let args = WpQueryArgs {
            search: Some(q.clone()),
            ..WpQueryArgs::default()
        };
        let posts = run_query(&state.core.db, args)
            .await
            .map(|r| r.posts)
            .unwrap_or_default();
        return Html(render_archive(
            &site,
            &format!("Search: {q}"),
            &posts,
            &state.shortcodes,
        ))
        .into_response();
    }

    match match_permalink(uri.path()) {
        RouteMatch::Home => {
            let res = run_query(&state.core.db, WpQueryArgs::default()).await;
            let posts = res.map(|r| r.posts).unwrap_or_default();
            Html(render_archive(&site, "Home", &posts, &state.shortcodes)).into_response()
        }
        RouteMatch::Feed => {
            let res = run_query(&state.core.db, WpQueryArgs::default()).await;
            let posts = res.map(|r| r.posts).unwrap_or_default();
            (
                StatusCode::OK,
                [(header::CONTENT_TYPE, "application/rss+xml; charset=utf-8")],
                render_rss2(&site, &posts),
            )
                .into_response()
        }
        RouteMatch::Sitemap => {
            let args = WpQueryArgs {
                posts_per_page: 100,
                ..WpQueryArgs::default()
            };
            let res = run_query(&state.core.db, args).await;
            let posts = res.map(|r| r.posts).unwrap_or_default();
            (
                StatusCode::OK,
                [(header::CONTENT_TYPE, "application/xml; charset=utf-8")],
                render_sitemap(&site, &posts),
            )
                .into_response()
        }
        RouteMatch::DatePost { slug, .. } | RouteMatch::SingleSlug { slug } => {
            if let Ok(Some(post)) = get_post_by_name(&state.core.db, &slug, "post").await {
                let comments = get_comments(&state.core.db, Some(post.id), true)
                    .await
                    .unwrap_or_default();
                return Html(render_single(&site, &post, &comments, &state.shortcodes))
                    .into_response();
            }
            if let Ok(Some(page)) = get_post_by_name(&state.core.db, &slug, "page").await {
                let comments = get_comments(&state.core.db, Some(page.id), true)
                    .await
                    .unwrap_or_default();
                return Html(render_single(&site, &page, &comments, &state.shortcodes))
                    .into_response();
            }
            (StatusCode::NOT_FOUND, Html(render_404(&site))).into_response()
        }
        RouteMatch::Category { slug } => {
            let posts = query_posts_by_term(&state.core.db, "category", &slug, 20)
                .await
                .unwrap_or_default();
            Html(render_archive(
                &site,
                &format!("Category: {slug}"),
                &posts,
                &state.shortcodes,
            ))
            .into_response()
        }
    }
}

async fn status_handler(State(state): State<AppState>) -> impl IntoResponse {
    let blogname = state.core.options.get_option("blogname").await.ok().flatten();
    let siteurl = state.core.options.get_option("siteurl").await.ok().flatten();
    let published_posts = state.core.db.published_post_count().await.unwrap_or(0);

    Json(SiteSummary {
        engine: "wp-rust (Phase 10)",
        wp_version: state.config.wp_version.clone(),
        blogname,
        siteurl,
        published_posts,
    })
}

async fn health_handler(State(state): State<AppState>) -> impl IntoResponse {
    match state.core.db.health_check().await {
        Ok(()) => (
            StatusCode::OK,
            Json(HealthResponse {
                status: "ok",
                db: "connected",
            }),
        ),
        Err(_) => (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(HealthResponse {
                status: "error",
                db: "disconnected",
            }),
        ),
    }
}

async fn posts_handler(
    State(state): State<AppState>,
    Query(args): Query<WpQueryArgs>,
) -> impl IntoResponse {
    match run_query(&state.core.db, args).await {
        Ok(res) => (StatusCode::OK, Json(res)).into_response(),
        Err(err) => (StatusCode::INTERNAL_SERVER_ERROR, err.to_string()).into_response(),
    }
}

async fn post_detail_handler(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> impl IntoResponse {
    match get_post(&state.core.db, id).await {
        Ok(Some(post)) => {
            let categories = get_object_terms(&state.core.db, post.id, "category")
                .await
                .unwrap_or_default();
            (StatusCode::OK, Json(PostDetail { post, categories })).into_response()
        }
        Ok(None) => (StatusCode::NOT_FOUND, "Post not found").into_response(),
        Err(err) => (StatusCode::INTERNAL_SERVER_ERROR, err.to_string()).into_response(),
    }
}

#[derive(Deserialize)]
struct CommentPostForm {
    comment_post_id: i64,
    author: String,
    email: String,
    comment: String,
}

async fn comments_post_handler(
    State(state): State<AppState>,
    Form(form): Form<CommentPostForm>,
) -> impl IntoResponse {
    let new_comment = NewComment {
        post_id: form.comment_post_id,
        author: form.author,
        author_email: form.email,
        author_url: String::new(),
        content: wp_formatting::kses::wp_kses_post(&form.comment),
        approved: true,
        parent: 0,
        user_id: 0,
    };
    let _ = insert_comment(&state.core.db, new_comment).await;
    if let Ok(Some(post)) = get_post(&state.core.db, form.comment_post_id).await {
        return Redirect::to(&format!("/{}/", post.post_name)).into_response();
    }
    Redirect::to("/").into_response()
}

async fn robots_handler() -> impl IntoResponse {
    (
        StatusCode::OK,
        [(header::CONTENT_TYPE, "text/plain; charset=utf-8")],
        "User-agent: *\nDisallow: /wp-admin/\nAllow: /wp-admin/admin-ajax.php\nSitemap: /wp-sitemap.xml\n",
    )
}

async fn xmlrpc_handler(body: String) -> impl IntoResponse {
    let xml = if body.contains("system.listMethods") {
        r#"<?xml version="1.0"?>
<methodResponse><params><param><value><array><data>
  <value><string>system.listMethods</string></value>
  <value><string>wp.getUsersBlogs</string></value>
</data></array></value></param></params></methodResponse>"#
    } else {
        r#"<?xml version="1.0"?>
<methodResponse><fault><value><struct>
  <member><name>faultCode</name><value><int>403</int></value></member>
  <member><name>faultString</name><value><string>XML-RPC method not enabled.</string></value></member>
</struct></value></fault></methodResponse>"#
    };
    (
        StatusCode::OK,
        [(header::CONTENT_TYPE, "text/xml; charset=utf-8")],
        xml,
    )
}

async fn plugins_handler(State(state): State<AppState>) -> impl IntoResponse {
    Json(state.plugins.list())
}

async fn uploads_handler(
    State(state): State<AppState>,
    Path(rel_path): Path<String>,
) -> impl IntoResponse {
    let uploads_root = state.config.abspath.join("wp-content/uploads");
    let Ok(base) = tokio::fs::canonicalize(&uploads_root).await else {
        return (StatusCode::NOT_FOUND, "Uploads directory not found").into_response();
    };

    let candidate = base.join(rel_path.trim_start_matches('/'));
    let Ok(resolved) = tokio::fs::canonicalize(&candidate).await else {
        return (StatusCode::NOT_FOUND, "File not found").into_response();
    };
    if !resolved.starts_with(&base) {
        return (StatusCode::FORBIDDEN, "Forbidden").into_response();
    }

    match tokio::fs::read(&resolved).await {
        Ok(bytes) => {
            let mime = match resolved.extension().and_then(|e| e.to_str()) {
                Some("png") => "image/png",
                Some("jpg") | Some("jpeg") => "image/jpeg",
                Some("gif") => "image/gif",
                Some("webp") => "image/webp",
                Some("svg") => "image/svg+xml",
                Some("pdf") => "application/pdf",
                Some("css") => "text/css; charset=utf-8",
                Some("js") => "application/javascript; charset=utf-8",
                _ => "application/octet-stream",
            };
            (StatusCode::OK, [(header::CONTENT_TYPE, mime)], bytes).into_response()
        }
        Err(_) => (StatusCode::NOT_FOUND, "File not found").into_response(),
    }
}

async fn terms_handler(
    State(state): State<AppState>,
    Path(taxonomy): Path<String>,
) -> impl IntoResponse {
    match get_terms(&state.core.db, &taxonomy).await {
        Ok(terms) => (StatusCode::OK, Json(terms)).into_response(),
        Err(err) => (StatusCode::INTERNAL_SERVER_ERROR, err.to_string()).into_response(),
    }
}
