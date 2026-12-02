//! HTTP-level end-to-end integration test against an ephemeral Axum server.

use std::sync::Arc;

use axum::routing::get;
use axum::Router;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use wp_admin::admin_router;
use wp_admin::install::run_wp_install;
use wp_auth::routes::{auth_router, AuthState};
use wp_auth::session::SessionManager;
use wp_core::WpCore;
use wp_db::WpDb;
use wp_hooks::HookRegistry;
use wp_rest::rest_router;

async fn send_http_get(addr: std::net::SocketAddr, path: &str) -> String {
    let mut stream = TcpStream::connect(addr).await.expect("connect");
    let req = format!("GET {path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n");
    stream.write_all(req.as_bytes()).await.expect("write");
    let mut buf = Vec::new();
    stream.read_to_end(&mut buf).await.expect("read");
    String::from_utf8_lossy(&buf).into_owned()
}

#[tokio::test]
async fn http_endpoints_respond_correctly() {
    let temp_db = std::env::temp_dir().join(format!(
        "wp_rust_http_{}_{}.sqlite",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));

    let db = WpDb::create_sqlite(temp_db.clone(), "wp_".to_string())
        .await
        .expect("create db");
    run_wp_install(
        &db,
        "http://localhost",
        "HTTP Test Site",
        "admin",
        "pass123",
        "admin@example.com",
    )
    .await
    .expect("install");

    let core = WpCore::init(db, HookRegistry::new())
        .await
        .expect("init core");
    let auth_state = AuthState {
        core: core.clone(),
        sessions: SessionManager::new(b"test-secret".to_vec()),
        table_prefix: "wp_".to_string(),
        wp_root: std::env::temp_dir(),
    };

    let app = Router::new()
        .route("/robots.txt", get(|| async { "User-agent: *\nDisallow: /wp-admin/\n" }))
        .merge(auth_router(auth_state.clone()))
        .merge(rest_router(auth_state.clone()))
        .merge(admin_router(auth_state));

    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("local_addr");
    let server = tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });

    let robots = send_http_get(addr, "/robots.txt").await;
    assert!(robots.starts_with("HTTP/1.1 200 OK"));
    assert!(robots.contains("Disallow: /wp-admin/"));

    let rest_index = send_http_get(addr, "/wp-json/").await;
    assert!(rest_index.starts_with("HTTP/1.1 200 OK"));
    assert!(rest_index.contains("HTTP Test Site"));

    let rest_posts = send_http_get(addr, "/wp-json/wp/v2/posts").await;
    assert!(rest_posts.starts_with("HTTP/1.1 200 OK"));
    assert!(rest_posts.contains("Hello world!"));

    let admin_unauth = send_http_get(addr, "/wp-admin/").await;
    assert!(admin_unauth.starts_with("HTTP/1.1 303 See Other"));

    let me_unauth = send_http_get(addr, "/api/me").await;
    assert!(me_unauth.starts_with("HTTP/1.1 401 Unauthorized"));

    server.abort();
    let _ = Arc::new(core);
    let _ = std::fs::remove_file(&temp_db);
}
