//! WordPress configuration loader (`wp-config.php` + SQLite drop-in path).

use std::fs;
use std::path::{Path, PathBuf};

use regex::Regex;
use serde::Serialize;
use thiserror::Error;

/// Errors returned while loading WordPress configuration.
#[derive(Debug, Error)]
pub enum ConfigError {
    #[error("failed to read {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("could not locate wp-config.php in {0}")]
    NotFound(PathBuf),
    #[error("invalid regex pattern: {0}")]
    Regex(#[from] regex::Error),
}

/// Database backend configured for this WordPress installation.
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum DatabaseBackend {
    Sqlite { path: PathBuf },
    Mysql {
        host: String,
        name: String,
        user: String,
        password: String,
        charset: String,
    },
}

/// Core configuration parsed from `wp-config.php` and `wp-includes/version.php`.
#[derive(Debug, Clone, Serialize)]
pub struct WpConfig {
    pub abspath: PathBuf,
    pub table_prefix: String,
    pub wp_debug: bool,
    pub wp_version: String,
    pub database: DatabaseBackend,
}

impl WpConfig {
    /// Load configuration from a WordPress root directory (containing `wp-config.php`).
    pub fn from_wp_root(wp_root: impl AsRef<Path>) -> Result<Self, ConfigError> {
        let abspath = wp_root.as_ref().to_path_buf();
        let config_path = abspath.join("wp-config.php");
        if !config_path.exists() {
            return Err(ConfigError::NotFound(abspath));
        }

        let config_src = fs::read_to_string(&config_path).map_err(|source| ConfigError::Io {
            path: config_path.clone(),
            source,
        })?;

        let table_prefix =
            extract_php_var(&config_src, "table_prefix")?.unwrap_or_else(|| "wp_".to_string());
        let wp_debug = extract_define_bool(&config_src, "WP_DEBUG")?.unwrap_or(false);

        let wp_version = Self::read_wp_version(&abspath).unwrap_or_else(|| "unknown".to_string());

        let database = if let Some(sqlite_path) = Self::detect_sqlite_path(&abspath)? {
            DatabaseBackend::Sqlite { path: sqlite_path }
        } else {
            DatabaseBackend::Mysql {
                host: extract_define_str(&config_src, "DB_HOST")?
                    .unwrap_or_else(|| "localhost".to_string()),
                name: extract_define_str(&config_src, "DB_NAME")?.unwrap_or_default(),
                user: extract_define_str(&config_src, "DB_USER")?.unwrap_or_default(),
                password: extract_define_str(&config_src, "DB_PASSWORD")?.unwrap_or_default(),
                charset: extract_define_str(&config_src, "DB_CHARSET")?
                    .unwrap_or_else(|| "utf8mb4".to_string()),
            }
        };

        Ok(Self {
            abspath,
            table_prefix,
            wp_debug,
            wp_version,
            database,
        })
    }

    fn read_wp_version(abspath: &Path) -> Option<String> {
        let version_file = abspath.join("wp-includes/version.php");
        let src = fs::read_to_string(version_file).ok()?;
        extract_php_var(&src, "wp_version").ok().flatten()
    }

    fn detect_sqlite_path(abspath: &Path) -> Result<Option<PathBuf>, ConfigError> {
        let db_dropin = abspath.join("wp-content/db.php");
        let db_path_php = abspath.join("wp-content/database/db-path.php");
        if !db_dropin.exists() || !db_path_php.exists() {
            return Ok(None);
        }

        let src = fs::read_to_string(&db_path_php).map_err(|source| ConfigError::Io {
            path: db_path_php.clone(),
            source,
        })?;

        let re = Regex::new(r#"__DIR__\s*\.\s*['"]([^'"]+)['"]"#)?;
        if let Some(caps) = re.captures(&src) {
            let rel = caps[1].trim_start_matches('/');
            let resolved = abspath.join("wp-content/database").join(rel);
            return Ok(Some(resolved));
        }

        Ok(None)
    }
}

fn extract_define_str(src: &str, name: &str) -> Result<Option<String>, ConfigError> {
    let pattern = format!(
        r#"define\s*\(\s*['"]{}['"]\s*,\s*['"]([^'"]*)['"]\s*\)"#,
        regex::escape(name)
    );
    let re = Regex::new(&pattern)?;
    Ok(re.captures(src).map(|c| c[1].to_string()))
}

fn extract_define_bool(src: &str, name: &str) -> Result<Option<bool>, ConfigError> {
    let pattern = format!(
        r#"define\s*\(\s*['"]{}['"]\s*,\s*(true|false)\s*\)"#,
        regex::escape(name)
    );
    let re = Regex::new(&pattern)?;
    Ok(re.captures(src).map(|c| &c[1] == "true"))
}

fn extract_php_var(src: &str, name: &str) -> Result<Option<String>, ConfigError> {
    let pattern = format!(
        r#"\${}\s*=\s*['"]([^'"]*)['"]\s*;"#,
        regex::escape(name)
    );
    let re = Regex::new(&pattern)?;
    Ok(re.captures(src).map(|c| c[1].to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_php_constants_and_vars() {
        let sample = r#"
            define( 'DB_NAME', 'wordpress' );
            define( 'WP_DEBUG', true );
            $table_prefix = 'wp_';
        "#;
        assert_eq!(
            extract_define_str(sample, "DB_NAME").unwrap().as_deref(),
            Some("wordpress")
        );
        assert_eq!(extract_define_bool(sample, "WP_DEBUG").unwrap(), Some(true));
        assert_eq!(
            extract_php_var(sample, "table_prefix").unwrap().as_deref(),
            Some("wp_")
        );
    }
}
