//! WordPress Style Engine & `theme.json` loader (`wp-includes/style-engine.php`).

use std::fs;
use std::path::Path;

use serde_json::Value;

/// Extract CSS custom properties (`--wp--preset--color--*`) from a `theme.json` file.
pub fn generate_theme_json_css(wp_root: &Path) -> String {
    let path = wp_root.join("wp-includes/theme.json");
    let Ok(raw) = fs::read_to_string(path) else {
        return String::new();
    };
    let Ok(json) = serde_json::from_str::<Value>(&raw) else {
        return String::new();
    };

    let mut vars = Vec::new();
    if let Some(palette) = json
        .pointer("/settings/color/palette")
        .and_then(|v| v.as_array())
    {
        for item in palette {
            if let (Some(slug), Some(color)) = (
                item.get("slug").and_then(|v| v.as_str()),
                item.get("color").and_then(|v| v.as_str()),
            ) {
                vars.push(format!("--wp--preset--color--{slug}: {color};"));
            }
        }
    }

    if vars.is_empty() {
        String::new()
    } else {
        format!(":root {{ {} }}", vars.join(" "))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_theme_json_returns_empty() {
        assert_eq!(generate_theme_json_css(Path::new("/nonexistent")), "");
    }
}
