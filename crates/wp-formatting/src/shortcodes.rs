//! WordPress Shortcode API (`wp-includes/shortcodes.php`).

use std::collections::HashMap;
use std::sync::{Arc, RwLock};

use regex::Regex;

pub type ShortcodeFn = Arc<dyn Fn(&HashMap<String, String>, Option<&str>) -> String + Send + Sync>;

/// Thread-safe shortcode registry (`add_shortcode`, `do_shortcode`).
#[derive(Default, Clone)]
pub struct ShortcodeRegistry {
    handlers: Arc<RwLock<HashMap<String, ShortcodeFn>>>,
}

impl ShortcodeRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add_shortcode<F>(&self, tag: &str, handler: F)
    where
        F: Fn(&HashMap<String, String>, Option<&str>) -> String + Send + Sync + 'static,
    {
        self.handlers
            .write()
            .expect("shortcodes lock poisoned")
            .insert(tag.to_string(), Arc::new(handler));
    }

    /// Execute registered shortcodes in `content` (`do_shortcode`).
    pub fn do_shortcode(&self, content: &str) -> String {
        if !content.contains('[') {
            return content.to_string();
        }
        let open_re = Regex::new(r"\[([a-zA-Z0-9_-]+)([^\]]*)\]").expect("valid shortcode regex");
        let attr_re =
            Regex::new(r#"([a-zA-Z0-9_-]+)\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s"']+))"#)
                .expect("valid attr regex");

        let handlers = self.handlers.read().expect("shortcodes lock poisoned");
        let mut out = String::with_capacity(content.len());
        let mut cursor = 0;

        while cursor < content.len() {
            let Some(caps) = open_re.captures(&content[cursor..]) else {
                out.push_str(&content[cursor..]);
                break;
            };
            let full = caps.get(0).expect("match 0");
            let match_start = cursor + full.start();
            let match_end = cursor + full.end();
            out.push_str(&content[cursor..match_start]);

            let tag = &caps[1];
            let Some(handler) = handlers.get(tag) else {
                out.push_str(full.as_str());
                cursor = match_end;
                continue;
            };

            let mut attrs = HashMap::new();
            for acap in attr_re.captures_iter(&caps[2]) {
                let key = acap[1].to_string();
                let val = acap
                    .get(2)
                    .or_else(|| acap.get(3))
                    .or_else(|| acap.get(4))
                    .map(|m| m.as_str().to_string())
                    .unwrap_or_default();
                attrs.insert(key, val);
            }

            let close_tag = format!("[/{tag}]");
            if let Some(rel_close) = content[match_end..].find(&close_tag) {
                let inner = &content[match_end..match_end + rel_close];
                out.push_str(&handler(&attrs, Some(inner)));
                cursor = match_end + rel_close + close_tag.len();
            } else {
                out.push_str(&handler(&attrs, None));
                cursor = match_end;
            }
        }

        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_paired_and_self_closing_shortcodes() {
        let reg = ShortcodeRegistry::new();
        reg.add_shortcode("badge", |attrs, inner| {
            let color = attrs.get("color").map(String::as_str).unwrap_or("blue");
            format!("<span class=\"badge-{color}\">{}</span>", inner.unwrap_or(""))
        });
        let out = reg.do_shortcode(r#"Hello [badge color="red"]New[/badge]!"#);
        assert_eq!(out, r#"Hello <span class="badge-red">New</span>!"#);
    }
}
