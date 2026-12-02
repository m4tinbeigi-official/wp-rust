//! WordPress Localization / i18n (`wp-includes/l10n.php`).

use std::collections::HashMap;

/// Lightweight WordPress translation catalog (`__`, `_e`).
#[derive(Debug, Clone)]
pub struct Translator {
    locale: String,
    messages: HashMap<String, String>,
}

impl Translator {
    pub fn new(locale: &str) -> Self {
        let mut messages = HashMap::new();
        if locale.starts_with("fa") {
            messages.insert("Home".to_string(), "خانه".to_string());
            messages.insert("No posts found.".to_string(), "هیچ نوشته‌ای یافت نشد.".to_string());
            messages.insert("Log In".to_string(), "ورود".to_string());
            messages.insert("Comments".to_string(), "دیدگاه‌ها".to_string());
            messages.insert("Search".to_string(), "جستجو".to_string());
        }
        Self {
            locale: locale.to_string(),
            messages,
        }
    }

    pub fn locale(&self) -> &str {
        &self.locale
    }

    /// Equivalent to `__($text, 'default')`.
    pub fn translate<'a>(&'a self, text: &'a str) -> &'a str {
        self.messages.get(text).map(String::as_str).unwrap_or(text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn translates_known_strings_and_falls_back() {
        let fa = Translator::new("fa_IR");
        assert_eq!(fa.translate("Home"), "خانه");
        assert_eq!(fa.translate("Untranslated"), "Untranslated");
    }
}
