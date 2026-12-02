//! End-to-end WordPress lifecycle test on an isolated temporary SQLite database.

use wp_admin::install::run_wp_install;
use wp_auth::caps::UserCaps;
use wp_auth::password::wp_check_password;
use wp_core::bookmarks::{get_bookmarks, insert_bookmark};
use wp_core::comment::{
    delete_comment, get_comments, insert_comment, set_comment_status, NewComment,
};
use wp_core::multisite::get_sites;
use wp_core::post::{get_post, update_post};
use wp_core::privacy::export_personal_data;
use wp_core::query::{query_posts_by_term, run_query, WpQueryArgs};
use wp_core::revision::{get_post_revisions, save_post_revision};
use wp_core::taxonomy::{get_terms, insert_term};
use wp_core::user::get_user_by_login;
use wp_core::WpCore;
use wp_db::WpDb;
use wp_hooks::HookRegistry;

#[tokio::test]
async fn full_wordpress_install_and_crud_lifecycle() {
    let temp_db = std::env::temp_dir().join(format!(
        "wp_rust_e2e_{}_{}.sqlite",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));

    let db = WpDb::create_sqlite(temp_db.clone(), "wp_".to_string())
        .await
        .expect("create sqlite db");

    run_wp_install(
        &db,
        "http://localhost:8088",
        "RustPress E2E",
        "admin",
        "super-secret-123",
        "admin@example.com",
    )
    .await
    .expect("run wp install");

    let hooks = HookRegistry::new();
    let core = WpCore::init(db.clone(), hooks).await.expect("init WpCore");

    // 1. Options preloaded
    assert_eq!(
        core.options.get_option("blogname").await.unwrap().as_deref(),
        Some("RustPress E2E")
    );

    // 2. Admin user + PHPass password + capabilities
    let admin = get_user_by_login(&core.db, "admin")
        .await
        .unwrap()
        .expect("admin exists");
    assert!(wp_check_password("super-secret-123", &admin.user_pass));
    assert!(!wp_check_password("wrong", &admin.user_pass));

    let caps = UserCaps::load_for_user(&core.db, "wp_", admin.id).await;
    assert!(caps.can("manage_options"));
    assert!(caps.can("publish_posts"));

    // 3. Posts & category query
    let q = run_query(&core.db, WpQueryArgs::default()).await.unwrap();
    assert_eq!(q.found_posts, 1);
    let post = &q.posts[0];
    assert_eq!(post.post_title, "Hello world!");

    let cat_posts = query_posts_by_term(&core.db, "category", "uncategorized", 10)
        .await
        .unwrap();
    assert_eq!(cat_posts.len(), 1);

    // 4. Comments
    let cid = insert_comment(
        &core.db,
        NewComment {
            post_id: post.id,
            author: "Tester".into(),
            author_email: "tester@example.com".into(),
            author_url: String::new(),
            content: "Great Rust port!".into(),
            approved: true,
            parent: 0,
            user_id: 0,
        },
    )
    .await
    .unwrap();
    assert!(cid > 0);
    let comments = get_comments(&core.db, Some(post.id), true).await.unwrap();
    assert_eq!(comments.len(), 1);

    // 5. Revisions + update
    let rev_id = save_post_revision(&core.db, post).await.unwrap();
    assert!(rev_id > 0);
    assert!(update_post(&core.db, post.id, "Updated Title", "<p>New</p>", "publish")
        .await
        .unwrap());
    let updated = get_post(&core.db, post.id).await.unwrap().unwrap();
    assert_eq!(updated.post_title, "Updated Title");
    let revs = get_post_revisions(&core.db, post.id).await.unwrap();
    assert_eq!(revs.len(), 1);

    // 6. Term insertion, comment moderation, and multisite fallback
    let tt_id = insert_term(&core.db, "Rust", "rust", "category", "Rust posts")
        .await
        .unwrap();
    assert!(tt_id > 0);
    assert_eq!(get_terms(&core.db, "category").await.unwrap().len(), 2);

    assert!(set_comment_status(&core.db, cid, "0").await.unwrap());
    assert_eq!(get_comments(&core.db, Some(post.id), true).await.unwrap().len(), 0);
    assert!(delete_comment(&core.db, cid).await.unwrap());
    assert_eq!(get_sites(&core.db).await.unwrap().len(), 0);

    // 7. Bookmarks & Privacy export
    let lid = insert_bookmark(&core.db, "Rust", "https://www.rust-lang.org", "Rust Lang")
        .await
        .unwrap();
    assert!(lid > 0);
    assert_eq!(get_bookmarks(&core.db).await.unwrap().len(), 1);
    let privacy = export_personal_data(&core.db, "admin@example.com")
        .await
        .unwrap();
    assert_eq!(privacy.user.unwrap().user_login, "admin");

    let _ = std::fs::remove_file(&temp_db);
}
