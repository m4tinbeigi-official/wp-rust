# wp-rust

Rewriting WordPress core in **Rust** — file by file, module by module.

> قراره کل وردپرس رو با زبان Rust بازنویسی کنیم! این مخزن شامل معماری ماژولار (Cargo Workspace) برای مهاجرت تدریجی هسته وردپرس از PHP به Rust است.

## Architecture (Cargo Workspace — 10 Crates + HTTP Server)

- `crates/wp-config`: Configuration loader (`wp-config.php`, `wp-includes/version.php`, SQLite drop-in detection)
- `crates/wp-db`: Database abstraction layer (`class-wpdb.php`, `wp-admin/includes/schema.php`, SQLite via `libsqlite3-sys`)
- `crates/wp-hooks`: Event / Hook system (`plugin.php` — `add_action`, `add_filter`) & native `WpPlugin` architecture
- `crates/wp-core`: Core models & queries (`option.php`, `meta.php`, `post.php`, `taxonomy.php`, `user.php`, `comment.php`, `revision.php`, `nav-menu.php`, `media.php`, `multisite`, `widgets.php`, `l10n.php`, `query.php`)
- `crates/wp-formatting`: Escaping, HTML sanitization (`kses.php`), `ShortcodeRegistry` (`shortcodes.php`), and Gutenberg block parser (`blocks.php`)
- `crates/wp-theme`: Permalink matcher (`rewrite.php`), HTML5 renderer (`template-loader.php` + comments), RSS 2.0 & `wp-sitemap.xml`
- `crates/wp-auth`: PHPass (`$P$`/`$H$`) password verification, `UserCaps`, HMAC-SHA256 sessions & nonces, and `wp-login.php`
- `crates/wp-rest`: WordPress REST API (`/wp-json/`, `/wp-json/wp/v2/{posts,pages,categories,tags,menus,media,users,comments,settings,revisions}`)
- `crates/wp-admin`: Admin dashboard (`install.php`, `index.php`, `edit.php`, `post.php`, `post-new.php`, `upload.php`, `edit-tags.php`, `users.php`, `edit-comments.php`, `options-general.php`, `themes.php`, `site-health.php`, `export.php`, `admin-ajax.php`)
- `crates/wp-cron`: Background `tokio` cron scheduler (`wp-cron.php`, scheduled future-post publishing)
- `src/main.rs`: `Axum` HTTP server (`index.php`, `wp-comments-post.php`, `robots.txt`, `xmlrpc.php`, `/wp-content/uploads/*`)

## Quick Start

```bash
WP_ROOT=/path/to/wordpress PORT=8088 cargo run --offline
```

Run all unit and end-to-end integration tests:

```bash
cargo test --workspace --offline
```
