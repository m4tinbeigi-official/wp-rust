//! WordPress Rust HTTP server entrypoint (Phase 0 bootstrap).

use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;

use axum::extract::State;
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::routing::get;
use axum::{Json, Router};
use serde::Serialize;
use tracing_subscriber::EnvFilter;
use wp_config::WpConfig;
use wp_db::WpDb;

#[derive(Clone)]
struct AppState {
    config: Arc<WpConfig>,
    db: WpDb,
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
    db.health_check().await?;
    tracing::info!("Connected to WordPress database");

    let state = AppState {
        config: Arc::new(config),
        db,
    };

    let app = Router::new()
        .route("/", get(index_handler))
        .route("/health", get(health_handler))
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
    let blogname = state.db.get_option("blogname").await.ok().flatten();
    let siteurl = state.db.get_option("siteurl").await.ok().flatten();
    let published_posts = state.db.published_post_count().await.unwrap_or(0);

    Json(SiteSummary {
        engine: "wp-rust (Phase 0)",
        wp_version: state.config.wp_version.clone(),
        blogname,
        siteurl,
        published_posts,
    })
}

async fn health_handler(State(state): State<AppState>) -> impl IntoResponse {
    match state.db.health_check().await {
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
