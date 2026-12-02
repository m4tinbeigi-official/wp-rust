//! WordPress HTML sanitization (`wp-includes/kses.php`).

use regex::Regex;

/// Strip dangerous tags (`script`, `iframe`, `object`, `embed`, `style`) and inline `on*` handlers (`wp_kses_post`).
pub fn wp_kses_post(html: &str) -> String {
    let mut current = html.to_string();
    for tag in ["script", "iframe", "object", "embed", "style"] {
        let block_re = Regex::new(&format!(
            r"(?is)<\s*{tag}\b[^>]*>.*?<\s*/\s*{tag}\s*>"
        ))
        .expect("valid kses block regex");
        current = block_re.replace_all(&current, "").into_owned();
    }

    let dangerous_self =
        Regex::new(r"(?is)<\s*/?\s*(script|iframe|object|embed|style)\b[^>]*>")
            .expect("valid kses self regex");
    let event_attrs =
        Regex::new(r#"(?is)\s+on[a-z]+\s*=\s*("[^"]*"|'[^']*'|[^\s>]+)"#)
            .expect("valid event attr regex");
    let js_urls =
        Regex::new(r#"(?is)(href|src)\s*=\s*(['"])\s*javascript:[^'"]*['"]"#)
            .expect("valid js url regex");

    let step2 = dangerous_self.replace_all(&current, "");
    let step3 = event_attrs.replace_all(&step2, "");
    let step4 = js_urls.replace_all(&step3, "$1=$2#$2");
    step4.into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_scripts_and_event_handlers() {
        let dirty = r#"<p onclick="alert(1)">Hi</p><script>evil()</script><a href="javascript:steal()">link</a>"#;
        let clean = wp_kses_post(dirty);
        assert_eq!(clean, r##"<p>Hi</p><a href="#">link</a>"##);
    }
}
