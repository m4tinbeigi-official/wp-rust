# wp-rust

Rewriting WordPress core in **Rust** — file by file, module by module.

> قراره کل وردپرس رو با زبان Rust بازنویسی کنیم! این مخزن شامل معماری ماژولار (Cargo Workspace) برای مهاجرت تدریجی هسته وردپرس از PHP به Rust است.

## Architecture (Cargo Workspace)

- `crates/wp-config`: Configuration loader (`wp-config.php`, `wp-includes/version.php`, SQLite drop-in detection)
- `crates/wp-db`: Database abstraction layer (`class-wpdb.php` equivalent, SQLite via `libsqlite3-sys`)
- `crates/wp-hooks`: Event / Hook system (`plugin.php` — `add_action`, `add_filter`) & native `WpPlugin` architecture
- `crates/wp-core`: Core models & queries (`option.php`, `meta.php`, `post.php`, `taxonomy.php`, `user.php`, `comment.php`, `query.php`)
- `crates/wp-formatting`: Escaping, HTML sanitization (`kses.php`), `ShortcodeRegistry` (`shortcodes.php`), and Gutenberg block parser (`blocks.php`)
- `crates/wp-theme`: Permalink matcher (`rewrite.php`), HTML5 renderer (`template-loader.php`), RSS 2.0 & `wp-sitemap.xml`
- `crates/wp-auth`: PHPass (`$P$`/`$H$`) password verification, `UserCaps`, HMAC-SHA256 sessions & nonces, and `wp-login.php`
- `crates/wp-rest`: WordPress REST API (`/wp-json/`, `/wp-json/wp/v2/{posts,pages,categories,tags,comments,settings}`)
- `crates/wp-admin`: Admin dashboard (`/wp-admin/index.php`, `edit.php`, `post-new.php`, `edit-comments.php`, `options-general.php`)
- `crates/wp-cron`: Background `tokio` cron scheduler (`wp-cron.php`, scheduled future-post publishing)
- `src/main.rs`: `Axum` HTTP server (`index.php` + `wp-blog-header.php`) & static `/wp-content/uploads/*` serving

## Quick Start

```bash
WP_ROOT=/path/to/wordpress PORT=8088 cargo run --offline
```

## Key Routes

- `GET /` & Permalinks (`/{slug}/`, `/{yyyy}/{mm}/{dd}/{slug}/`) — HTML5 frontend
- `GET /feed` & `GET /wp-sitemap.xml` — RSS 2.0 & XML Sitemap
- `GET/POST /wp-login.php` & `GET /wp-admin/` — Authentication & Admin Dashboard
- `GET /wp-json/` & `/wp-json/wp/v2/*` — WordPress REST API
- `GET /api/status`, `GET /api/plugins`, `GET /health` — Server status & health
