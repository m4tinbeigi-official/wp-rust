//! WordPress RSS2 Feed & XML Sitemap generators (`wp-includes/{feed-rss2,sitemaps}.php`).

use wp_core::post::WpPost;
use wp_formatting::{esc_html, esc_url};

use crate::rewrite::post_permalink_path;
use crate::templates::SiteContext;

/// Render an RSS 2.0 XML feed for published posts.
pub fn render_rss2(site: &SiteContext<'_>, posts: &[WpPost]) -> String {
    let title = esc_html(site.blogname);
    let desc = esc_html(site.blogdescription);
    let base = site.siteurl.trim_end_matches('/');
    let link = esc_url(base);

    let mut items = String::new();
    for post in posts {
        let p_title = esc_html(&post.post_title);
        let p_link = esc_url(&format!("{base}{}", post_permalink_path(&post.post_name)));
        let p_date = esc_html(&post.post_date_gmt);
        let p_content = esc_html(&post.post_content);
        items.push_str(&format!(
            "    <item>\n      <title>{p_title}</title>\n      <link>{p_link}</link>\n      <guid>{p_link}</guid>\n      <pubDate>{p_date}</pubDate>\n      <description>{p_content}</description>\n    </item>\n"
        ));
    }

    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<rss version="2.0">
  <channel>
    <title>{title}</title>
    <link>{link}</link>
    <description>{desc}</description>
{items}  </channel>
</rss>"#
    )
}

/// Render `wp-sitemap.xml` for published posts.
pub fn render_sitemap(site: &SiteContext<'_>, posts: &[WpPost]) -> String {
    let base = site.siteurl.trim_end_matches('/');
    let mut urls = format!("  <url><loc>{}</loc></url>\n", esc_url(base));

    for post in posts {
        let loc = esc_url(&format!("{base}{}", post_permalink_path(&post.post_name)));
        let lastmod = esc_html(&post.post_modified_gmt);
        urls.push_str(&format!(
            "  <url><loc>{loc}</loc><lastmod>{lastmod}</lastmod></url>\n"
        ));
    }

    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">
{urls}</urlset>"#
    )
}
