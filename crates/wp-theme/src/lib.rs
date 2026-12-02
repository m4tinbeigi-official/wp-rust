//! WordPress Theme, Rewrite & Feed Engine (`wp-includes/{rewrite,link-template,template-loader,sitemaps}.php`).

pub mod feeds;
pub mod rewrite;
pub mod style_engine;
pub mod templates;

use wp_core::post::WpPost;
use wp_formatting::blocks::do_blocks;
use wp_formatting::kses::wp_kses_post;
use wp_formatting::shortcodes::ShortcodeRegistry;
use wp_formatting::wpautop;

/// Run the WordPress `the_content` rendering pipeline on a post.
pub fn render_post_content(post: &WpPost, shortcodes: &ShortcodeRegistry) -> String {
    let blocked = do_blocks(&post.post_content);
    let with_shortcodes = shortcodes.do_shortcode(&blocked);
    let paragraphed = wpautop(&with_shortcodes);
    wp_kses_post(&paragraphed)
}
