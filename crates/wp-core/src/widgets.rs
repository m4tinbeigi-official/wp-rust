//! WordPress Widgets & Sidebars (`wp-includes/widgets.php`).

use std::sync::Arc;

/// Trait implemented by sidebar widgets (`WP_Widget`).
pub trait WpWidget: Send + Sync {
    fn id_base(&self) -> &'static str;
    fn name(&self) -> &'static str;
    fn render(&self, title: &str) -> String;
}

/// Registry of available WordPress widgets.
#[derive(Default, Clone)]
pub struct WidgetRegistry {
    widgets: Vec<Arc<dyn WpWidget>>,
}

impl WidgetRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register(&mut self, widget: impl WpWidget + 'static) {
        self.widgets.push(Arc::new(widget));
    }

    pub fn list_names(&self) -> Vec<(&'static str, &'static str)> {
        self.widgets
            .iter()
            .map(|w| (w.id_base(), w.name()))
            .collect()
    }
}

/// Built-in Search widget (`WP_Widget_Search`).
pub struct SearchWidget;

impl WpWidget for SearchWidget {
    fn id_base(&self) -> &'static str {
        "search"
    }

    fn name(&self) -> &'static str {
        "Search"
    }

    fn render(&self, title: &str) -> String {
        format!(
            r#"<section class="widget widget_search"><h3>{title}</h3><form method="get" action="/"><input type="search" name="s" placeholder="Search..." /><button type="submit">Search</button></form></section>"#
        )
    }
}
