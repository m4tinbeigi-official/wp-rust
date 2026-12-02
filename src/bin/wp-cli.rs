//! Native Rust WP-CLI (`wp-cli`) for managing WordPress from the terminal.

use std::path::PathBuf;

use wp_config::WpConfig;
use wp_core::options::OptionStore;
use wp_core::query::{run_query, WpQueryArgs};
use wp_core::user::list_users;
use wp_db::WpDb;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() {
        print_usage();
        return Ok(());
    }

    let wp_root = std::env::var("WP_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|_| {
            let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
            if cwd.join("wp-config.php").exists() {
                cwd
            } else {
                cwd.parent().map(PathBuf::from).unwrap_or(cwd)
            }
        });

    let config = WpConfig::from_wp_root(&wp_root)?;
    let db = WpDb::connect(&config).await?;

    match args.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
        ["db", "check"] => {
            db.health_check().await?;
            println!("Success: Database connected (WordPress {}).", config.wp_version);
        }
        ["option", "get", key] => {
            let opts = OptionStore::new(db);
            match opts.get_option(key).await? {
                Some(v) => println!("{v}"),
                None => eprintln!("Option '{key}' not found."),
            }
        }
        ["option", "update", key, val] => {
            let opts = OptionStore::new(db);
            opts.update_option(key, val).await?;
            println!("Success: Updated '{key}'.");
        }
        ["post", "list"] => {
            let res = run_query(&db, WpQueryArgs::default()).await?;
            for p in res.posts {
                println!("{}\t{}\t{}\t{}", p.id, p.post_status, p.post_date, p.post_title);
            }
        }
        ["user", "list"] => {
            let users = list_users(&db, 50).await?;
            for u in users {
                println!("{}\t{}\t{}", u.id, u.user_login, u.user_email);
            }
        }
        _ => print_usage(),
    }

    Ok(())
}

fn print_usage() {
    println!(
        "wp-cli (Rust) — WordPress CLI\n\
         Usage:\n  \
           wp-cli db check\n  \
           wp-cli option get <name>\n  \
           wp-cli option update <name> <value>\n  \
           wp-cli post list\n  \
           wp-cli user list"
    );
}
