//! WordPress Plugin/Hook API (equivalent to `wp-includes/plugin.php`).
//!
//! Provides thread-safe `add_action` / `do_action` and `add_filter` / `apply_filters`
//! with priority ordering (`i32`, default `10`).

pub mod plugins;

use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, RwLock};

use serde_json::Value;

pub type ActionFn = Arc<dyn Fn(&[Value]) + Send + Sync>;
pub type FilterFn = Arc<dyn Fn(Value, &[Value]) -> Value + Send + Sync>;

/// Thread-safe registry for WordPress actions and filters.
#[derive(Default, Clone)]
pub struct HookRegistry {
    actions: Arc<RwLock<HashMap<String, BTreeMap<i32, Vec<ActionFn>>>>>,
    filters: Arc<RwLock<HashMap<String, BTreeMap<i32, Vec<FilterFn>>>>>,
}

impl HookRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    /// Register an action callback for `hook_name` at `priority` (WordPress default: `10`).
    pub fn add_action<F>(&self, hook_name: &str, priority: i32, callback: F)
    where
        F: Fn(&[Value]) + Send + Sync + 'static,
    {
        let mut guard = self.actions.write().expect("actions lock poisoned");
        guard
            .entry(hook_name.to_string())
            .or_default()
            .entry(priority)
            .or_default()
            .push(Arc::new(callback));
    }

    /// Execute all action callbacks registered for `hook_name` in priority order.
    pub fn do_action(&self, hook_name: &str, args: &[Value]) {
        let callbacks: Vec<ActionFn> = {
            let guard = self.actions.read().expect("actions lock poisoned");
            match guard.get(hook_name) {
                Some(by_prio) => by_prio.values().flatten().cloned().collect(),
                None => return,
            }
        };

        for cb in callbacks {
            cb(args);
        }
    }

    /// Register a filter callback for `hook_name` at `priority` (WordPress default: `10`).
    pub fn add_filter<F>(&self, hook_name: &str, priority: i32, callback: F)
    where
        F: Fn(Value, &[Value]) -> Value + Send + Sync + 'static,
    {
        let mut guard = self.filters.write().expect("filters lock poisoned");
        guard
            .entry(hook_name.to_string())
            .or_default()
            .entry(priority)
            .or_default()
            .push(Arc::new(callback));
    }

    /// Pass `value` through all filter callbacks registered for `hook_name` in priority order.
    pub fn apply_filters(&self, hook_name: &str, mut value: Value, args: &[Value]) -> Value {
        let callbacks: Vec<FilterFn> = {
            let guard = self.filters.read().expect("filters lock poisoned");
            match guard.get(hook_name) {
                Some(by_prio) => by_prio.values().flatten().cloned().collect(),
                None => return value,
            }
        };

        for cb in callbacks {
            value = cb(value, args);
        }
        value
    }

    /// Return true if any action or filter is registered on `hook_name`.
    pub fn has_hook(&self, hook_name: &str) -> bool {
        let has_action = self
            .actions
            .read()
            .expect("actions lock poisoned")
            .get(hook_name)
            .is_some_and(|m| !m.is_empty());
        let has_filter = self
            .filters
            .read()
            .expect("filters lock poisoned")
            .get(hook_name)
            .is_some_and(|m| !m.is_empty());
        has_action || has_filter
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicI32, Ordering};

    #[test]
    fn filters_execute_in_priority_order() {
        let hooks = HookRegistry::new();
        hooks.add_filter("the_title", 20, |val, _| {
            Value::String(format!("{} [20]", val.as_str().unwrap_or_default()))
        });
        hooks.add_filter("the_title", 5, |val, _| {
            Value::String(format!("[5] {}", val.as_str().unwrap_or_default()))
        });

        let out = hooks.apply_filters("the_title", Value::String("Hello".into()), &[]);
        assert_eq!(out, Value::String("[5] Hello [20]".into()));
    }

    #[test]
    fn actions_execute_all_callbacks() {
        let hooks = HookRegistry::new();
        let counter = Arc::new(AtomicI32::new(0));
        let c1 = counter.clone();
        let c2 = counter.clone();

        hooks.add_action("init", 10, move |_| {
            c1.fetch_add(1, Ordering::SeqCst);
        });
        hooks.add_action("init", 10, move |_| {
            c2.fetch_add(2, Ordering::SeqCst);
        });

        hooks.do_action("init", &[]);
        assert_eq!(counter.load(Ordering::SeqCst), 3);
    }
}
