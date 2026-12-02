//! WordPress Gutenberg Block Parser & Renderer (`wp-includes/blocks.php`).

use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Parsed Gutenberg block (`WP_Block_Parser_Block`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WpBlock {
    pub block_name: Option<String>,
    pub attrs: Value,
    pub inner_html: String,
}

/// Parse top-level Gutenberg block comments (`<!-- wp:name {...} --> ... <!-- /wp:name -->`).
pub fn parse_blocks(content: &str) -> Vec<WpBlock> {
    let open_re =
        Regex::new(r"(?s)<!--\s+wp:([a-z0-9/_-]+)(?:\s+(\{.*?\}))?\s+-->").expect("valid block regex");

    let mut blocks = Vec::new();
    let mut cursor = 0;

    while cursor < content.len() {
        let Some(caps) = open_re.captures(&content[cursor..]) else {
            let tail = content[cursor..].trim();
            if !tail.is_empty() {
                blocks.push(WpBlock {
                    block_name: None,
                    attrs: Value::Null,
                    inner_html: tail.to_string(),
                });
            }
            break;
        };

        let full = caps.get(0).expect("match 0");
        let match_start = cursor + full.start();
        let match_end = cursor + full.end();

        if match_start > cursor {
            let raw = content[cursor..match_start].trim();
            if !raw.is_empty() {
                blocks.push(WpBlock {
                    block_name: None,
                    attrs: Value::Null,
                    inner_html: raw.to_string(),
                });
            }
        }

        let name = caps[1].to_string();
        let attrs = caps
            .get(2)
            .and_then(|m| serde_json::from_str::<Value>(m.as_str()).ok())
            .unwrap_or(Value::Null);

        let close_marker = format!("<!-- /wp:{name} -->");
        if let Some(rel_close) = content[match_end..].find(&close_marker) {
            let inner_html = content[match_end..match_end + rel_close].trim().to_string();
            blocks.push(WpBlock {
                block_name: Some(name),
                attrs,
                inner_html,
            });
            cursor = match_end + rel_close + close_marker.len();
        } else {
            blocks.push(WpBlock {
                block_name: Some(name),
                attrs,
                inner_html: String::new(),
            });
            cursor = match_end;
        }
    }

    blocks
}

/// Render parsed blocks into clean HTML (`do_blocks`).
pub fn do_blocks(content: &str) -> String {
    let blocks = parse_blocks(content);
    if blocks.is_empty() {
        return content.to_string();
    }
    blocks
        .into_iter()
        .map(|b| b.inner_html)
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_renders_paragraph_block() {
        let raw = "<!-- wp:paragraph -->\n<p>Welcome to WordPress.</p>\n<!-- /wp:paragraph -->";
        let blocks = parse_blocks(raw);
        assert_eq!(blocks.len(), 1);
        assert_eq!(blocks[0].block_name.as_deref(), Some("paragraph"));
        assert_eq!(do_blocks(raw), "<p>Welcome to WordPress.</p>");
    }
}
