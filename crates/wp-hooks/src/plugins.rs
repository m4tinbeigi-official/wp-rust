//! WordPress Rust Plugin Architecture (`WpPlugin` trait & `PluginManager`).

use std::sync::Arc;

use serde::Serialize;

use crate::HookRegistry;

/// Metadata describing a registered Rust WordPress plugin.
#[derive(Debug, Clone, Serialize)]
pub struct PluginMeta {
    pub slug: &'static str,
    pub name: &'static str,
    pub version: &'static str,
    pub description: &'static str,
}

/// Trait implemented by native Rust WordPress plugins.
pub trait WpPlugin: Send + Sync {
    fn meta(&self) -> PluginMeta;
    fn register(&self, hooks: &HookRegistry);
}

/// Manages active Rust plugins and registers their hooks on startup.
#[derive(Default, Clone)]
pub struct PluginManager {
    plugins: Vec<Arc<dyn WpPlugin>>,
}

impl PluginManager {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register_plugin(&mut self, plugin: impl WpPlugin + 'static, hooks: &HookRegistry) {
        plugin.register(hooks);
        self.plugins.push(Arc::new(plugin));
    }

    pub fn list(&self) -> Vec<PluginMeta> {
        self.plugins.iter().map(|p| p.meta()).collect()
    }
}

/// Built-in classic WordPress example plugin (`wp-content/plugins/hello.php` equivalent).
pub struct HelloRustPlugin;

impl WpPlugin for HelloRustPlugin {
    fn meta(&self) -> PluginMeta {
        PluginMeta {
            slug: "hello-rust",
            name: "Hello Rust",
            version: "0.1.0",
            description: "Classic WordPress Hello Dolly example ported as a native Rust plugin.",
        }
    }

    fn register(&self, hooks: &HookRegistry) {
        hooks.add_filter("wp_rust_footer_badge", 10, |val, _| {
            let base = val.as_str().unwrap_or("");
            serde_json::Value::String(format!("{base} · Hello Rust Plugin Active"))
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registers_plugin_and_runs_its_filter() {
        let hooks = HookRegistry::new();
        let mut mgr = PluginManager::new();
        mgr.register_plugin(HelloRustPlugin, &hooks);

        assert_eq!(mgr.list().len(), 1);
        assert_eq!(mgr.list()[0].slug, "hello-rust");

        let out = hooks.apply_filters(
            "wp_rust_footer_badge",
            serde_json::Value::String("wp-rust".into()),
            &[],
        );
        assert_eq!(
            out,
            serde_json::Value::String("wp-rust · Hello Rust Plugin Active".into())
        );
    }
}
