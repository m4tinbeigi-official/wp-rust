//! WordPress Roles & Capabilities (`wp-includes/capabilities.php`).

use std::collections::HashSet;

use serde_json::Value;
use wp_core::meta::maybe_unserialize_php;
use wp_core::user::get_user_meta;
use wp_db::WpDb;

/// Resolved roles and capabilities for a WordPress user.
#[derive(Debug, Clone, Default)]
pub struct UserCaps {
    pub roles: Vec<String>,
    pub caps: HashSet<String>,
}

impl UserCaps {
    /// Load capabilities from `wp_usermeta` (`{prefix}capabilities`).
    pub async fn load_for_user(db: &WpDb, table_prefix: &str, user_id: i64) -> Self {
        let meta_key = format!("{table_prefix}capabilities");
        let raw = get_user_meta(db, user_id, &meta_key)
            .await
            .ok()
            .flatten()
            .unwrap_or_default();

        Self::from_serialized(&raw)
    }

    /// Parse serialized `wp_capabilities` string into roles and expanded capabilities.
    pub fn from_serialized(raw: &str) -> Self {
        let mut out = Self::default();
        if let Value::Object(map) = maybe_unserialize_php(raw) {
            for (key, val) in map {
                let enabled = match val {
                    Value::Bool(b) => b,
                    Value::Number(n) => n.as_i64().unwrap_or(0) != 0,
                    _ => false,
                };
                if enabled {
                    out.roles.push(key.clone());
                    for cap in expand_role_caps(&key) {
                        out.caps.insert((*cap).to_string());
                    }
                    out.caps.insert(key);
                }
            }
        }
        out
    }

    /// Equivalent to `user_can($user, $capability)`.
    pub fn can(&self, capability: &str) -> bool {
        self.caps.contains(capability)
    }
}

fn expand_role_caps(role: &str) -> &'static [&'static str] {
    match role {
        "administrator" => &[
            "manage_options",
            "edit_users",
            "list_users",
            "edit_posts",
            "edit_others_posts",
            "publish_posts",
            "delete_posts",
            "edit_pages",
            "publish_pages",
            "upload_files",
            "moderate_comments",
            "read",
        ],
        "editor" => &[
            "edit_posts",
            "edit_others_posts",
            "publish_posts",
            "delete_posts",
            "edit_pages",
            "publish_pages",
            "upload_files",
            "moderate_comments",
            "read",
        ],
        "author" => &["edit_posts", "publish_posts", "delete_posts", "upload_files", "read"],
        "contributor" => &["edit_posts", "delete_posts", "read"],
        "subscriber" => &["read"],
        _ => &[],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_administrator_capabilities() {
        let raw = r#"a:1:{s:13:"administrator";b:1;}"#;
        let caps = UserCaps::from_serialized(raw);
        assert!(caps.can("manage_options"));
        assert!(caps.can("publish_posts"));
        assert!(caps.can("read"));
    }
}
