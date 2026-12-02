//! WordPress Rust HTTP server entrypoint (Phase 0 + Phase 1 core APIs).

use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::routing::get;
use axum::{Json, Router};
use serde::Serialize;
use tracing_subscriber::EnvFilter;
use wp_config::WpConfig;
use wp_core::post::{get_post, WpPost};
use wp_core::query::{run_query, WpQueryArgs};
use wp_core::taxonomy::{get_object_terms, get_terms, WpTerm};
use wp_core::WpCore;
use wp_db::WpDb;
use wp_hooks::HookRegistry;

#[derive(Clone)]
struct AppState {
    config: Arc<WpConfig>,
    core: WpCore,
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

    let state = AppState {
        config: Arc::new(config),
        core,
    };

    let app = Router::new()
        .route("/", get(index_handler))
        .route("/health", get(health_handler))
        .route("/api/posts", get(posts_handler))
        .route("/api/posts/{id}", get(post_detail_handler))
        .route("/api/terms/{taxonomy}", get(terms_handler))
        .with_state(state);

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

async fn index_handler(State(state): State<AppState>) -> impl IntoResponse {
    let blogname = state.core.options.get_option("blogname").await.ok().flatten();
    let siteurl = state.core.options.get_option("siteurl").await.ok().flatten();
    let published_posts = state.core.db.published_post_count().await.unwrap_or(0);

    Json(SiteSummary {
        engine: "wp-rust (Phase 1)",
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

async fn terms_handler(
    State(state): State<AppState>,
    Path(taxonomy): Path<String>,
) -> impl IntoResponse {
    match get_terms(&state.core.db, &taxonomy).await {
        Ok(terms) => (StatusCode::OK, Json(terms)).into_response(),
        Err(err) => (StatusCode::INTERNAL_SERVER_ERROR, err.to_string()).into_response(),
    }
}
