//! WordPress URL Rewrite & Permalink Matcher (`wp-includes/rewrite.php`).

use regex::Regex;

/// Resolved WordPress route from an incoming request path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RouteMatch {
    Home,
    Feed,
    Sitemap,
    Category { slug: String },
    DatePost {
        year: String,
        month: String,
        day: String,
        slug: String,
    },
    SingleSlug { slug: String },
}

/// Match an incoming URL path against standard WordPress permalink rules.
pub fn match_permalink(path: &str) -> RouteMatch {
    let trimmed = path.trim_matches('/');
    if trimmed.is_empty() {
        return RouteMatch::Home;
    }
    if trimmed == "feed" || trimmed == "feed/rss2" {
        return RouteMatch::Feed;
    }
    if trimmed == "wp-sitemap.xml" || trimmed == "sitemap.xml" {
        return RouteMatch::Sitemap;
    }
    if let Some(cat_slug) = trimmed.strip_prefix("category/") {
        return RouteMatch::Category {
            slug: cat_slug.trim_matches('/').to_string(),
        };
    }

    let date_re = Regex::new(r"^(\d{4})/(\d{2})/(\d{2})/([^/]+)$").expect("valid date regex");
    if let Some(caps) = date_re.captures(trimmed) {
        return RouteMatch::DatePost {
            year: caps[1].to_string(),
            month: caps[2].to_string(),
            day: caps[3].to_string(),
            slug: caps[4].to_string(),
        };
    }

    RouteMatch::SingleSlug {
        slug: trimmed.to_string(),
    }
}

/// Build a canonical permalink path for a post (`get_permalink`).
pub fn post_permalink_path(post_name: &str) -> String {
    format!("/{}/", post_name.trim_matches('/'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_standard_permalinks() {
        assert_eq!(match_permalink("/"), RouteMatch::Home);
        assert_eq!(match_permalink("/feed/"), RouteMatch::Feed);
        assert_eq!(match_permalink("/wp-sitemap.xml"), RouteMatch::Sitemap);
        assert_eq!(
            match_permalink("/category/news/"),
            RouteMatch::Category {
                slug: "news".into()
            }
        );
        assert_eq!(
            match_permalink("/2026/12/02/hello-world/"),
            RouteMatch::DatePost {
                year: "2026".into(),
                month: "12".into(),
                day: "02".into(),
                slug: "hello-world".into(),
            }
        );
        assert_eq!(
            match_permalink("/hello-world/"),
            RouteMatch::SingleSlug {
                slug: "hello-world".into()
            }
        );
    }
}
