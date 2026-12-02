//! WordPress core domain models and queries (`wp-includes/{option,meta,post,taxonomy,query}.php`).

pub mod bookmarks;
pub mod comment;
pub mod l10n;
pub mod media;
pub mod meta;
pub mod multisite;
pub mod nav_menu;
pub mod options;
pub mod post;
pub mod privacy;
pub mod query;
pub mod revision;
pub mod taxonomy;
pub mod user;
pub mod widgets;

use thiserror::Error;
use wp_db::{DbError, WpDb};
use wp_hooks::HookRegistry;

use crate::options::OptionStore;

/// Errors returned by `wp-core` operations.
#[derive(Debug, Error)]
pub enum CoreError {
    #[error("database error: {0}")]
    Db(#[from] DbError),
    #[error("invalid argument: {0}")]
    InvalidArgument(String),
}

/// Shared WordPress core context.
#[derive(Clone)]
pub struct WpCore {
    pub db: WpDb,
    pub hooks: HookRegistry,
    pub options: OptionStore,
}

impl WpCore {
    /// Initialize `WpCore` and preload `autoload` options into memory.
    pub async fn init(db: WpDb, hooks: HookRegistry) -> Result<Self, CoreError> {
        let options = OptionStore::new(db.clone());
        options.preload_autoload().await?;
        Ok(Self { db, hooks, options })
    }
}
