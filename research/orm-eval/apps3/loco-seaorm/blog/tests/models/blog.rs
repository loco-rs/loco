use blog::{
    app::App,
    models::{
        _entities::{comments, post_tags, posts, tags, users},
        posts::NewPost,
    },
};
use loco_rs::testing::prelude::*;
use migration::Migrator;
use migration::MigratorTrait;
use sea_orm::{
    ActiveModelTrait, ActiveValue::Set, ConnectionTrait, EntityTrait, ModelTrait, PaginatorTrait,
    QueryFilter,
};
use serial_test::serial;

use crate::support::{attach, comment, draft, post_at, tag, user};

fn validation_fields<T: std::fmt::Debug>(result: Result<T, sea_orm::DbErr>) -> Vec<String> {
    match result {
        Err(sea_orm::DbErr::Custom(json)) => {
            let map: std::collections::BTreeMap<String, serde_json::Value> =
                serde_json::from_str(&json).expect("validation json");
            map.into_keys().collect()
        }
        other => panic!("expected a validation error, got {other:?}"),
    }
}

#[tokio::test]
#[serial]
async fn user_rejects_bad_or_duplicate_email() {
    let db = boot_test::<App>().await.unwrap().app_context.db;
    let new = |email: &str| users::ActiveModel {
        name: Set("Ann".into()),
        email: Set(email.into()),
        password: Set("secret".into()),
        ..Default::default()
    };
    assert_eq!(validation_fields(new("nope").insert(&db).await), ["email"]);
    user(&db, "Ann").await;
    assert!(new("ann@example.com").insert(&db).await.is_err());
}

#[tokio::test]
#[serial]
async fn post_requires_title_content_and_limits_title_length() {
    let db = boot_test::<App>().await.unwrap().app_context.db;
    let ann = user(&db, "Ann").await;
    let new = |title: String, content: &str| posts::ActiveModel {
        author_id: Set(ann.id),
        title: Set(title),
        content: Set(content.into()),
        ..Default::default()
    };
    assert_eq!(
        validation_fields(new("".into(), "c").insert(&db).await),
        ["title"]
    );
    assert_eq!(
        validation_fields(new("t".into(), "").insert(&db).await),
        ["content"]
    );
    assert_eq!(
        validation_fields(new("x".repeat(201), "c").insert(&db).await),
        ["title"]
    );
    assert!(new("x".repeat(200), "c").insert(&db).await.is_ok());
}

#[tokio::test]
#[serial]
async fn post_slug_is_generated_from_title_and_must_be_unique() {
    let db = boot_test::<App>().await.unwrap().app_context.db;
    let ann = user(&db, "Ann").await;
    assert_eq!(draft(&db, &ann, "Hello, World!").await.slug, "hello-world");
    let again = posts::ActiveModel {
        author_id: Set(ann.id),
        title: Set("Hello, World!".into()),
        content: Set("c".into()),
        ..Default::default()
    }
    .insert(&db)
    .await;
    assert_eq!(validation_fields(again), ["slug"]);
}

#[tokio::test]
#[serial]
async fn published_scope_excludes_drafts_and_future_posts() {
    let db = boot_test::<App>().await.unwrap().app_context.db;
    let ann = user(&db, "Ann").await;
    draft(&db, &ann, "draft").await;
    post_at(&db, &ann, "past", 1).await;
    post_at(&db, &ann, "future", -1).await;
    let titles: Vec<String> = posts::Entity::published()
        .all(&db)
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
    let db = boot_test::<App>().await.unwrap().app_context.db;
    let ann = user(&db, "Ann").await;
    post_at(&db, &ann, "oldest", 3).await;
    post_at(&db, &ann, "newest", 1).await;
    post_at(&db, &ann, "middle", 2).await;
    let titles: Vec<String> = posts::Entity::recent(posts::Entity::published())
        .all(&db)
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
    let db = boot_test::<App>().await.unwrap().app_context.db;
    let ann = user(&db, "Ann").await;
    let post = draft(&db, &ann, "Post").await;
    comment(&db, &post, &ann, "one").await;
    let second = comment(&db, &post, &ann, "two").await;
    assert_eq!(
        posts::Entity::find_by_id(post.id)
            .one(&db)
            .await
            .unwrap()
            .unwrap()
            .comments_count,
        2
    );
    second.delete(&db).await.unwrap();
    assert_eq!(
        posts::Entity::find_by_id(post.id)
            .one(&db)
            .await
            .unwrap()
            .unwrap()
            .comments_count,
        1
    );
}

#[tokio::test]
#[serial]
async fn tags_attach_to_posts_and_tagged_scope_finds_them() {
    let db = boot_test::<App>().await.unwrap().app_context.db;
    let ann = user(&db, "Ann").await;
    let rust = tag(&db, "rust").await;
    let ruby = tag(&db, "ruby").await;
    let first = draft(&db, &ann, "First").await;
    let second = draft(&db, &ann, "Second").await;
    attach(&db, &first, &[&rust, &ruby]).await;
    attach(&db, &second, &[&rust]).await;
    let count = |name: &'static str| {
        let db = db.clone();
        async move {
            posts::Entity::find()
                .filter(posts::Entity::tagged(name))
                .count(&db)
                .await
                .unwrap()
        }
    };
    assert_eq!(count("rust").await, 2);
    assert_eq!(count("ruby").await, 1);
    assert_eq!(count("go").await, 0);
}

#[tokio::test]
#[serial]
async fn feed_loads_authors_and_tags_and_paginates() {
    let db = boot_test::<App>().await.unwrap().app_context.db;
    let ann = user(&db, "Ann").await;
    let rust = tag(&db, "rust").await;
    for n in 1..=5 {
        let post = post_at(&db, &ann, &format!("Post {n}"), n).await;
        attach(&db, &post, &[&rust]).await;
    }
    let page = posts::Entity::feed(&db, 2, 2, None).await.unwrap();
    assert_eq!((page.total, page.total_pages, page.items.len()), (5, 3, 2));
    assert_eq!(page.items[0].post.title, "Post 3");
    assert_eq!(page.items[0].author.name, "Ann");
    assert_eq!(page.items[0].tags[0].name, "rust");
    assert_eq!(
        posts::Entity::feed(&db, 1, 2, Some("go"))
            .await
            .unwrap()
            .total,
        0
    );
}

#[tokio::test]
#[serial]
async fn create_with_tags_rolls_back_everything_on_failure() {
    let db = boot_test::<App>().await.unwrap().app_context.db;
    let ann = user(&db, "Ann").await;
    let new = NewPost {
        title: "Doomed".into(),
        content: "text".into(),
        author_id: ann.id,
        tags: vec!["fine".into(), "x".repeat(31)],
        publish: true,
    };
    let result = posts::Entity::create_with_tags(&db, &new).await;
    match result {
        Err(loco_rs::model::ModelError::DbErr(sea_orm::DbErr::Custom(json))) => {
            assert!(json.contains("\"name\""));
        }
        other => panic!("expected a tag validation error, got {other:?}"),
    }
    assert_eq!(posts::Entity::find().count(&db).await.unwrap(), 0);
    assert_eq!(tags::Entity::find().count(&db).await.unwrap(), 0);
}

#[tokio::test]
#[serial]
async fn destroying_a_post_destroys_its_comments() {
    let db = boot_test::<App>().await.unwrap().app_context.db;
    let ann = user(&db, "Ann").await;
    let post = draft(&db, &ann, "Post").await;
    comment(&db, &post, &ann, "one").await;
    comment(&db, &post, &ann, "two").await;
    post.delete(&db).await.unwrap();
    assert_eq!(comments::Entity::find().count(&db).await.unwrap(), 0);
    assert_eq!(post_tags::Entity::find().count(&db).await.unwrap(), 0);
}

#[tokio::test]
#[serial]
async fn migration_renames_body_to_content_and_is_reversible() {
    let db = boot_test::<App>().await.unwrap().app_context.db;
    let has = |column: &'static str| {
        let db = db.clone();
        async move {
            let sql = "SELECT COUNT(*) AS n FROM pragma_table_info('posts') WHERE name = ?";
            let stmt = sea_orm::Statement::from_sql_and_values(
                db.get_database_backend(),
                sql,
                [column.into()],
            );
            let row = db.query_one_raw(stmt).await.unwrap().unwrap();
            row.try_get::<i64>("", "n").unwrap() == 1
        }
    };
    assert!(has("content").await && !has("body").await);
    Migrator::down(&db, Some(1)).await.unwrap();
    assert!(has("body").await && !has("content").await);
    Migrator::up(&db, None).await.unwrap();
    assert!(has("content").await);
}
