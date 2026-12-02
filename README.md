# wp-rust

Rewriting WordPress core in **Rust** — file by file, module by module.

> قراره کل وردپرس رو با زبان Rust بازنویسی کنیم! این مخزن شامل معماری ماژولار (Cargo Workspace) برای مهاجرت تدریجی هسته وردپرس از PHP به Rust است.

## Architecture (Cargo Workspace)

- `crates/wp-config`: Configuration loader (`wp-config.php`, `wp-includes/version.php`, SQLite drop-in detection)
- `crates/wp-db`: Database abstraction layer (`class-wpdb.php` equivalent, SQLite via `libsqlite3-sys`)
- `crates/wp-hooks`: Event / Hook system (`wp-includes/plugin.php` — `add_action`, `add_filter`) *(in progress)*
- `crates/wp-core`: Core models & queries (`option.php`, `meta.php`, `post.php`, `taxonomy.php`, `query.php`) *(in progress)*
- `src/main.rs`: `Axum` HTTP server (`index.php` + `wp-blog-header.php`)

## Quick Start

```bash
WP_ROOT=/path/to/wordpress PORT=8088 cargo run --offline
```

Endpoints (Phase 0):
- `GET /health` — Database & server health check
- `GET /` — Live WordPress site summary (`blogname`, `siteurl`, `wp_version`, `published_posts`)
