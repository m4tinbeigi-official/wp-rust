//! WordPress Formatting API (`wp-includes/{formatting,kses,shortcodes,blocks}.php`).

pub mod blocks;
pub mod kses;
pub mod shortcodes;

/// Escape HTML special characters (`esc_html`).
pub fn esc_html(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#039;"),
            _ => out.push(ch),
        }
    }
    out
}

/// Escape HTML attribute values (`esc_attr`).
pub fn esc_attr(input: &str) -> String {
    esc_html(input)
}

/// Sanitize and escape a URL (`esc_url`), rejecting `javascript:` / `data:` / `vbscript:`.
pub fn esc_url(input: &str) -> String {
    let trimmed = input.trim();
    let lower = trimmed.to_ascii_lowercase();
    if lower.starts_with("javascript:")
        || lower.starts_with("vbscript:")
        || lower.starts_with("data:")
    {
        return String::new();
    }
    esc_attr(trimmed)
}

/// Convert a string into a URL-friendly slug (`sanitize_title`).
pub fn sanitize_title(input: &str) -> String {
    let mut slug = String::with_capacity(input.len());
    let mut prev_dash = false;
    for ch in input.chars() {
        if ch.is_ascii_alphanumeric() {
            slug.push(ch.to_ascii_lowercase());
            prev_dash = false;
        } else if (ch.is_whitespace() || ch == '-' || ch == '_') && !prev_dash && !slug.is_empty()
        {
            slug.push('-');
            prev_dash = true;
        }
    }
    slug.trim_end_matches('-').to_string()
}

/// Convert double line breaks into `<p>` paragraphs (`wpautop`, simplified).
pub fn wpautop(input: &str) -> String {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    // If content already has block-level HTML tags, return as-is.
    if trimmed.contains("<p>") || trimmed.contains("<div") || trimmed.contains("<h1") {
        return trimmed.to_string();
    }

    trimmed
        .split("\n\n")
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .map(|p| format!("<p>{}</p>", p.replace('\n', "<br />\n")))
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escapes_html_and_urls() {
        assert_eq!(esc_html("<script>\"a\"</script>"), "&lt;script&gt;&quot;a&quot;&lt;/script&gt;");
        assert_eq!(esc_url("javascript:alert(1)"), "");
        assert_eq!(esc_url("https://example.com/?a=1&b=2"), "https://example.com/?a=1&amp;b=2");
    }

    #[test]
    fn sanitizes_titles_and_paragraphs() {
        assert_eq!(sanitize_title("Hello, World! 2026"), "hello-world-2026");
        assert_eq!(wpautop("First\n\nSecond"), "<p>First</p>\n<p>Second</p>");
    }
}
