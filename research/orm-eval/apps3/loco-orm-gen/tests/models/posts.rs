use crate::support::{boot_test, comment, draft, new_post, post_at, tag, user};
use blog::{
    app::App,
    models::{comments::Comment, posts::Post, tags::Tag, users::User},
};
use loco_rs::{
    app::Hooks,
    orm::{error::ErrorKey, migrate::Migrator},
    prelude::*,
};
use serial_test::serial;

/// Whether `result` failed validation on `column`.
fn invalid_on<T, C: ErrorKey>(result: orm::Result<T>, column: C) -> bool {
    match result {
        Err(orm::Error::Validation(errors)) => errors.kinds_on(column).count() > 0,
        _ => false,
    }
}

#[tokio::test]
#[serial]
async fn user_rejects_bad_or_duplicate_email() {
    let boot = boot_test().await.expect("boot");
    let db = &boot.app_context.db;
    assert!(invalid_on(
        User::new()
            .name("Ann")
            .email("nope")
            .password("x")
            .create(db)
            .await,
        User::email
    ));
    user(db, "Ann").await;
    assert!(invalid_on(
        User::new()
            .name("Ann 2")
            .password("x")
            .email("ann@example.com")
            .create(db)
            .await,
        User::email
    ));
}

#[tokio::test]
#[serial]
async fn post_requires_title_content_and_limits_title_length() {
    let boot = boot_test().await.expect("boot");
    let db = &boot.app_context.db;
    let ann = user(db, "Ann").await;
    let new = || Post::new().author_id(ann.id);
    assert!(invalid_on(
        new().title("").content("c").create(db).await,
        Post::title
    ));
    assert!(invalid_on(
        new().title("t").content("").create(db).await,
        Post::content
    ));
    assert!(invalid_on(
        new().title("x".repeat(201)).content("c").create(db).await,
        Post::title
    ));
    assert!(new()
        .title("x".repeat(200))
        .content("c")
        .create(db)
        .await
        .is_ok());
}

#[tokio::test]
#[serial]
async fn post_slug_is_generated_from_title_and_must_be_unique() {
    let boot = boot_test().await.expect("boot");
    let db = &boot.app_context.db;
    let ann = user(db, "Ann").await;
    assert_eq!(draft(db, &ann, "Hello, World!").await.slug, "hello-world");
    let again = Post::new()
        .author_id(ann.id)
        .title("Hello, World!")
        .content("c")
        .create(db)
        .await;
    assert!(invalid_on(again, Post::slug));
}

#[tokio::test]
#[serial]
async fn published_scope_excludes_drafts_and_future_posts() {
    let boot = boot_test().await.expect("boot");
    let db = &boot.app_context.db;
    let ann = user(db, "Ann").await;
    draft(db, &ann, "draft").await;
    post_at(db, &ann, "past", 1).await;
    post_at(db, &ann, "future", -1).await;
    let titles: Vec<String> = Post::filter(Post::only_published())
        .all(db)
        .await
        .unwrap()
        .into_iter()
        .map(|p| p.title)
        .collect();
    assert_eq!(titles, ["past"]);
}

#[tokio::test]
#[serial]
async fn recent_scope_orders_newest_first() {
    let boot = boot_test().await.expect("boot");
    let db = &boot.app_context.db;
    let ann = user(db, "Ann").await;
    post_at(db, &ann, "oldest", 3).await;
    post_at(db, &ann, "newest", 1).await;
    post_at(db, &ann, "middle", 2).await;
    let titles: Vec<String> = Post::filter(Post::only_published())
        .scope(Post::recent)
        .all(db)
        .await
        .unwrap()
        .into_iter()
        .map(|p| p.title)
        .collect();
    assert_eq!(titles, ["newest", "middle", "oldest"]);
}

#[tokio::test]
#[serial]
async fn comment_counter_cache_follows_create_and_destroy() {
    let boot = boot_test().await.expect("boot");
    let db = &boot.app_context.db;
    let ann = user(db, "Ann").await;
    let post = draft(db, &ann, "Post").await;
    comment(db, &post, &ann, "one").await;
    let second = comment(db, &post, &ann, "two").await;
    assert_eq!(Post::find(post.id, db).await.unwrap().comments_count, 2);
    second.destroy(db).await.unwrap();
    assert_eq!(Post::find(post.id, db).await.unwrap().comments_count, 1);
}

#[tokio::test]
#[serial]
async fn tags_attach_to_posts_and_tagged_scope_finds_them() {
    let boot = boot_test().await.expect("boot");
    let db = &boot.app_context.db;
    let ann = user(db, "Ann").await;
    let rust = tag(db, "rust").await;
    let ruby = tag(db, "ruby").await;
    let first = draft(db, &ann, "First").await;
    let second = draft(db, &ann, "Second").await;
    first
        .assoc(Post::tags)
        .replace(&[rust.clone(), ruby], db)
        .await
        .unwrap();
    second.assoc(Post::tags).replace(&[rust], db).await.unwrap();
    assert_eq!(
        Post::filter(Post::tagged("rust")).count(db).await.unwrap(),
        2
    );
    assert_eq!(
        Post::filter(Post::tagged("ruby")).count(db).await.unwrap(),
        1
    );
    assert_eq!(Post::filter(Post::tagged("go")).count(db).await.unwrap(), 0);
}

#[tokio::test]
#[serial]
async fn feed_loads_authors_and_tags_and_paginates() {
    let boot = boot_test().await.expect("boot");
    let db = &boot.app_context.db;
    let ann = user(db, "Ann").await;
    let rust = tag(db, "rust").await;
    for n in 1..=5 {
        let post = post_at(db, &ann, &format!("Post {n}"), n).await;
        post.assoc(Post::tags)
            .replace(std::slice::from_ref(&rust), db)
            .await
            .unwrap();
    }
    let page = Post::feed(2, 2, None, db).await.unwrap();
    assert_eq!(
        (page.total_items, page.total_pages, page.items.len()),
        (5, 3, 2)
    );
    assert_eq!(page.items[0].title, "Post 3");
    assert_eq!(page.items[0].author().name, "Ann");
    assert_eq!(page.items[0].tags()[0].name, "rust");
    assert_eq!(
        Post::feed(1, 2, Some("go"), db).await.unwrap().total_items,
        0
    );
}

#[tokio::test]
#[serial]
async fn create_with_tags_rolls_back_everything_on_failure() {
    let boot = boot_test().await.expect("boot");
    let db = &boot.app_context.db;
    let ann = user(db, "Ann").await;
    let long = "x".repeat(31);
    let result = Post::create_with_tags(&new_post(&ann, "Doomed", &["fine", &long]), db).await;
    assert!(invalid_on(result, Tag::name));
    assert_eq!(Post::query().count(db).await.unwrap(), 0);
    assert_eq!(Tag::query().count(db).await.unwrap(), 0);
}

#[tokio::test]
#[serial]
async fn destroying_a_post_destroys_its_comments() {
    let boot = boot_test().await.expect("boot");
    let db = &boot.app_context.db;
    let ann = user(db, "Ann").await;
    let post = draft(db, &ann, "Post").await;
    comment(db, &post, &ann, "one").await;
    comment(db, &post, &ann, "two").await;
    post.destroy(db).await.unwrap();
    assert_eq!(Comment::query().count(db).await.unwrap(), 0);
}

#[tokio::test]
#[serial]
async fn migration_renames_body_to_content_and_is_reversible() {
    let boot = boot_test().await.expect("boot");
    let db = &boot.app_context.db;
    let migrator = Migrator::new(db, App::migrations());
    assert!(db.schema().column_exists("posts", "content").await.unwrap());
    assert!(!db.schema().column_exists("posts", "body").await.unwrap());
    migrator.down(1).await.unwrap();
    assert!(db.schema().column_exists("posts", "body").await.unwrap());
    migrator.up().await.unwrap();
    assert!(db.schema().column_exists("posts", "content").await.unwrap());
}
