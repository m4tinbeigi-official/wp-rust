//! WordPress HTML5 Theme Renderer (`wp-includes/template-loader.php`).

use wp_core::comment::WpComment;
use wp_core::post::WpPost;
use wp_core::widgets::{SearchWidget, WpWidget};
use wp_formatting::shortcodes::ShortcodeRegistry;
use wp_formatting::{esc_html, esc_url};

use crate::render_post_content;
use crate::rewrite::post_permalink_path;

/// Site metadata passed into theme templates.
pub struct SiteContext<'a> {
    pub blogname: &'a str,
    pub blogdescription: &'a str,
    pub siteurl: &'a str,
}

fn layout(site: &SiteContext<'_>, page_title: &str, body: &str) -> String {
    let title = esc_html(page_title);
    let blogname = esc_html(site.blogname);
    let desc = esc_html(site.blogdescription);
    let home = esc_url("/");
    let search_widget = SearchWidget.render("");

    format!(
        r#"<!DOCTYPE html>
<html lang="en">
<head>
  <meta charset="utf-8" />
  <meta name="viewport" content="width=device-width, initial-scale=1" />
  <title>{title} &#8211; {blogname}</title>
  <style>
    :root {{ color-scheme: light dark; }}
    body {{ font-family: system-ui, -apple-system, sans-serif; max-width: 740px; margin: 2rem auto; padding: 0 1.25rem; line-height: 1.7; }}
    header {{ border-bottom: 1px solid #8884; padding-bottom: 1rem; margin-bottom: 2rem; }}
    header h1 {{ margin: 0; font-size: 1.5rem; }}
    header p {{ margin: .25rem 0 0; opacity: .75; }}
    article {{ margin-bottom: 2.5rem; }}
    article h2 {{ margin-bottom: .25rem; }}
    .meta {{ font-size: .875rem; opacity: .7; margin-bottom: .75rem; }}
    footer {{ border-top: 1px solid #8884; padding-top: 1rem; margin-top: 3rem; font-size: .85rem; opacity: .7; }}
  </style>
</head>
<body>
  <header>
    <h1><a href="{home}">{blogname}</a></h1>
    <p>{desc}</p>
    {search_widget}
  </header>
  <main>{body}</main>
  <footer>Powered by <strong>wp-rust</strong> &middot; <a href="/wp-sitemap.xml">Sitemap</a> &middot; <a href="/feed">RSS</a></footer>
</body>
</html>"#
    )
}

/// Render the home / archive list of posts.
pub fn render_archive(
    site: &SiteContext<'_>,
    heading: &str,
    posts: &[WpPost],
    shortcodes: &ShortcodeRegistry,
) -> String {
    let mut items = String::new();
    if posts.is_empty() {
        items.push_str("<p>No posts found.</p>");
    } else {
        for post in posts {
            let title = esc_html(&post.post_title);
            let link = esc_url(&post_permalink_path(&post.post_name));
            let date = esc_html(&post.post_date);
            let content = render_post_content(post, shortcodes);
            items.push_str(&format!(
                "<article><h2><a href=\"{link}\">{title}</a></h2><div class=\"meta\">{date}</div><div>{content}</div></article>"
            ));
        }
    }
    layout(site, heading, &items)
}

/// Render a single post or page with approved comments and comment form.
pub fn render_single(
    site: &SiteContext<'_>,
    post: &WpPost,
    comments: &[WpComment],
    shortcodes: &ShortcodeRegistry,
) -> String {
    let title = esc_html(&post.post_title);
    let date = esc_html(&post.post_date);
    let content = render_post_content(post, shortcodes);

    let mut comments_html = String::new();
    for c in comments {
        comments_html.push_str(&format!(
            "<div style=\"border-top:1px solid #8883;padding:.75rem 0\"><strong>{}</strong> <span class=\"meta\">{}</span><p>{}</p></div>",
            esc_html(&c.comment_author),
            esc_html(&c.comment_date),
            esc_html(&c.comment_content)
        ));
    }

    let comment_form = if post.comment_status == "open" {
        format!(
            r#"<section style="margin-top:2.5rem;border-top:1px solid #8884;padding-top:1.25rem">
  <h3>Comments ({})</h3>
  {comments_html}
  <form method="post" action="/wp-comments-post.php" style="margin-top:1.5rem">
    <input type="hidden" name="comment_post_id" value="{}" />
    <p><label>Name<br /><input type="text" name="author" required style="width:100%;padding:6px" /></label></p>
    <p><label>Email<br /><input type="email" name="email" required style="width:100%;padding:6px" /></label></p>
    <p><label>Comment<br /><textarea name="comment" rows="4" required style="width:100%;padding:6px"></textarea></label></p>
    <button type="submit">Post Comment</button>
  </form>
</section>"#,
            comments.len(),
            post.id
        )
    } else {
        String::new()
    };

    let body = format!(
        "<article><h1>{title}</h1><div class=\"meta\">{date}</div><div>{content}</div>{comment_form}</article>"
    );
    layout(site, &post.post_title, &body)
}

/// Render a 404 Not Found page.
pub fn render_404(site: &SiteContext<'_>) -> String {
    layout(
        site,
        "Page not found",
        "<article><h1>404 &mdash; Not Found</h1><p>The requested page could not be found.</p></article>",
    )
}
