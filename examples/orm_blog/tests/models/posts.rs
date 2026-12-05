use loco_rs::{model::ModelError, prelude::*};
use orm_blog::{
    app::App,
    models::{
        comments::Comment,
        posts::{slugify, CreateParams, Listing, Post, PostStatus, UpdateParams},
        tags::Tag,
    },
};
use serial_test::serial;

use crate::support::{draft, published, user};

#[test]
fn slugs() {
    assert_eq!(slugify("Hello, World!"), "hello-world");
    assert_eq!(slugify("  --A  b--c "), "a-b-c");
    assert_eq!(slugify("***"), "");
}

#[tokio::test]
#[serial]
async fn create_draft_slugs_and_tags() {
    let boot = crate::support::boot().await;
    let db = &boot.app_context.db;
    let ada = user(db, "Ada").await;
    let one = draft(db, &ada, "Same Title", &["Rust", "rust", "ORM"]).await;
    let two = draft(db, &ada, "Same Title", &["rust"]).await;
    let three = draft(db, &ada, "!!!", &[]).await;
    assert_eq!(
        (one.slug.as_str(), two.slug.as_str(), three.slug.as_str()),
        ("same-title", "same-title-2", "post")
    );
    assert_eq!(one.status, PostStatus::Draft);
    assert!(one.published_at.is_none());
    assert_eq!(Tag::query().count(db).await.unwrap(), 2);
    let tags = one
        .related(Post::tags)
        .order_by(Tag::name)
        .all(db)
        .await
        .unwrap();
    assert_eq!(
        tags.iter().map(|t| t.slug.as_str()).collect::<Vec<_>>(),
        ["orm", "rust"]
    );
}

#[tokio::test]
#[serial]
async fn create_draft_rolls_back_as_a_whole() {
    let boot = crate::support::boot().await;
    let db = &boot.app_context.db;
    let ada = user(db, "Ada").await;
    // "Go" slugs to "go", but a tag with the slug "go" and another name exists, so
    // the post is inserted and then the tag insert hits the unique name... Here the tag
    // `Go` has the slug "golang": `find_or_create_all` finds no slug "go", inserts a tag
    // named "Go" and the unique index on `name` refuses it after the post row exists.
    Tag::new()
        .name("Go")
        .slug("golang")
        .create(db)
        .await
        .unwrap();
    let res = Post::create_draft(
        &ada,
        &CreateParams {
            title: "Rolled back".into(),
            body: "b".into(),
            tags: vec!["Go".into()],
        },
        db,
    )
    .await;
    assert!(
        matches!(
            res,
            Err(ModelError::EntityAlreadyExists | ModelError::Validation(_))
        ),
        "{res:?}"
    );
    assert_eq!(
        Post::query().count(db).await.unwrap(),
        0,
        "the post insert was rolled back"
    );
    assert_eq!(Tag::query().count(db).await.unwrap(), 1);
}

#[tokio::test]
#[serial]
async fn update_with_changes_only_what_is_given() {
    let boot = crate::support::boot().await;
    let db = &boot.app_context.db;
    let ada = user(db, "Ada").await;
    let post = draft(db, &ada, "Original", &["a", "b"]).await;
    let post = post
        .update_with(
            &UpdateParams {
                body: Some("new body".into()),
                ..Default::default()
            },
            db,
        )
        .await
        .unwrap();
    assert_eq!(
        (post.title.as_str(), post.body.as_str()),
        ("Original", "new body")
    );
    assert_eq!(post.related(Post::tags).count(db).await.unwrap(), 2);
    let post = post
        .update_with(
            &UpdateParams {
                tags: Some(vec![]),
                ..Default::default()
            },
            db,
        )
        .await
        .unwrap();
    assert_eq!(post.related(Post::tags).count(db).await.unwrap(), 0);
    // The tags themselves stay.
    assert_eq!(Tag::query().count(db).await.unwrap(), 2);
}

#[tokio::test]
#[serial]
async fn published_page_filters_and_edges() {
    let boot = crate::support::boot().await;
    let db = &boot.app_context.db;
    let ada = user(db, "Ada").await;
    let none = Post::published_page(&Listing::default(), 1, 10, db)
        .await
        .unwrap();
    assert_eq!((none.items.len(), none.total, none.total_pages), (0, 0, 0));

    for i in 0..5 {
        published(
            db,
            &ada,
            &format!("Post {i}"),
            if i % 2 == 0 { &["even"] } else { &[] },
        )
        .await;
    }
    draft(db, &ada, "Draft", &["even"]).await;

    let first = Post::published_page(&Listing::default(), 1, 2, db)
        .await
        .unwrap();
    assert_eq!(
        (first.items.len(), first.total, first.total_pages),
        (2, 5, 3)
    );
    assert_eq!(first.items[0].title, "Post 4");
    assert_eq!(first.items[0].author().name, "Ada");
    let last = Post::published_page(&Listing::default(), 3, 2, db)
        .await
        .unwrap();
    assert_eq!(last.items.len(), 1);
    let past = Post::published_page(&Listing::default(), 4, 2, db)
        .await
        .unwrap();
    assert_eq!(past.items.len(), 0);
    // Page 0 is a validation error from the ORM, not an empty page.
    let zero = Post::published_page(&Listing::default(), 0, 2, db).await;
    assert!(matches!(zero, Err(orm::Error::Validation(_))), "{zero:?}");

    let even = Listing {
        tag: Some("even".into()),
        author: None,
    };
    let page = Post::published_page(&even, 1, 10, db).await.unwrap();
    assert_eq!(page.total, 3);
    let nobody = Listing {
        tag: None,
        author: Some(ada.id.into_inner() + 100),
    };
    assert_eq!(
        Post::published_page(&nobody, 1, 10, db)
            .await
            .unwrap()
            .total,
        0
    );
}

#[tokio::test]
#[serial]
async fn deleting_a_post_deletes_its_comments_and_join_rows() {
    let boot = crate::support::boot().await;
    let db = &boot.app_context.db;
    let ada = user(db, "Ada").await;
    let bob = user(db, "Bob").await;
    let post = published(db, &ada, "Doomed", &["rust"]).await;
    Comment::add(&post, &bob, "bye", &boot.app_context.db)
        .await
        .unwrap();
    post.delete(db).await.unwrap();
    assert_eq!(Comment::query().count(db).await.unwrap(), 0);
    assert_eq!(Post::query().count(db).await.unwrap(), 0);
    let joins = loco_orm::raw::query::<(i64,)>("SELECT COUNT(*) FROM posts_tags")
        .one(db)
        .await
        .unwrap();
    assert_eq!(joins.0, 0, "the join rows went with the post");
    assert_eq!(Tag::query().count(db).await.unwrap(), 1, "the tag stays");
}

#[tokio::test]
#[serial]
async fn published_at_follows_the_clock() {
    let boot = crate::support::boot().await;
    let ctx = &boot.app_context;
    let ada = user(&ctx.db, "Ada").await;
    let post = draft(&ctx.db, &ada, "Timed", &[]).await;
    ctx.clock.freeze();
    ctx.clock.travel(chrono::Duration::hours(5));
    let expected = ctx.clock.now();
    let post = post.publish(&ctx.db).await.unwrap();
    let at = post.published_at.unwrap();
    // The ORM truncates to microseconds.
    assert!(
        (at - expected).num_milliseconds().abs() < 2,
        "{at} vs {expected}"
    );
    ctx.clock.travel(chrono::Duration::hours(1));
    let again = post.touch(&ctx.db).await.unwrap();
    assert_eq!((again.updated_at - at).num_minutes(), 60);
    ctx.clock.travel_back();
}

#[tokio::test]
#[serial]
async fn prune_drafts_deletes_only_old_drafts() {
    let boot = crate::support::boot().await;
    let ctx = &boot.app_context;
    let ada = user(&ctx.db, "Ada").await;
    ctx.clock.freeze();
    draft(&ctx.db, &ada, "Old draft", &[]).await;
    published(&ctx.db, &ada, "Old published", &[]).await;
    ctx.clock.travel(chrono::Duration::days(40));
    draft(&ctx.db, &ada, "Fresh draft", &[]).await;
    assert_eq!(Post::prune_drafts(30, &ctx.db).await.unwrap(), 1);
    let titles: Vec<String> = Post::query()
        .order_by(Post::id)
        .all(&ctx.db)
        .await
        .unwrap()
        .into_iter()
        .map(|p| p.title)
        .collect();
    assert_eq!(titles, ["Old published", "Fresh draft"]);
    ctx.clock.travel_back();
}

#[tokio::test]
#[serial]
async fn reading_time_rounds_up() {
    let boot = crate::support::boot().await;
    let db = &boot.app_context.db;
    let ada = user(db, "Ada").await;
    let post = draft(db, &ada, "Long", &[]).await;
    let long = post
        .change()
        .body("word ".repeat(450))
        .update(db)
        .await
        .unwrap();
    assert_eq!(
        long.set_reading_time(db).await.unwrap().reading_minutes,
        Some(3)
    );
}
