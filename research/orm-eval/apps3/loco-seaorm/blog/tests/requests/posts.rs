use blog::{
    app::App,
    models::_entities::{comments, posts, tags},
};
use loco_rs::testing::prelude::*;
use sea_orm::{EntityTrait, PaginatorTrait};
use serde_json::{json, Value};
use serial_test::serial;

use crate::support::{attach, comment, draft, post_at, tag, user};

#[tokio::test]
#[serial]
async fn index_lists_published_newest_first_with_author_tags_and_comment_count() {
    request::<App, _, _>(|server, ctx| async move {
        let ann = user(&ctx.db, "Ann").await;
        post_at(&ctx.db, &ann, "Old", 2).await;
        let new = post_at(&ctx.db, &ann, "New", 1).await;
        draft(&ctx.db, &ann, "Draft").await;
        let (ruby, api) = (tag(&ctx.db, "ruby").await, tag(&ctx.db, "api").await);
        attach(&ctx.db, &new, &[&ruby, &api]).await;
        comment(&ctx.db, &new, &ann, "Nice").await;

        let body: Value = server.get("/api/posts").await.json();
        let titles: Vec<&str> = body["data"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| p["title"].as_str().unwrap())
            .collect();
        assert_eq!(titles, ["New", "Old"]);
        let first = &body["data"][0];
        assert_eq!(first["author"], json!({ "id": ann.id, "name": "Ann" }));
        assert_eq!(first["tags"], json!(["api", "ruby"]));
        assert_eq!(first["comments_count"], 1);
        assert_eq!(first["slug"], "new");
        assert_eq!(
            body["meta"],
            json!({ "page": 1, "per_page": 20, "total": 2, "total_pages": 1 })
        );
    })
    .await;
}

#[tokio::test]
#[serial]
async fn index_paginates() {
    request::<App, _, _>(|server, ctx| async move {
        let ann = user(&ctx.db, "Ann").await;
        for n in 0..5 {
            post_at(&ctx.db, &ann, &format!("Post {n}"), n + 1).await;
        }
        let body: Value = server.get("/api/posts?page=2&per_page=2").await.json();
        let titles: Vec<&str> = body["data"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| p["title"].as_str().unwrap())
            .collect();
        assert_eq!(titles, ["Post 2", "Post 3"]);
        assert_eq!(
            body["meta"],
            json!({ "page": 2, "per_page": 2, "total": 5, "total_pages": 3 })
        );
    })
    .await;
}

#[tokio::test]
#[serial]
async fn index_filters_by_tag() {
    request::<App, _, _>(|server, ctx| async move {
        let ann = user(&ctx.db, "Ann").await;
        let rust = post_at(&ctx.db, &ann, "Rust post", 1).await;
        post_at(&ctx.db, &ann, "Other", 1).await;
        let t = tag(&ctx.db, "rust").await;
        attach(&ctx.db, &rust, &[&t]).await;

        let body: Value = server.get("/api/posts?tag=rust").await.json();
        assert_eq!(body["data"][0]["title"], "Rust post");
        assert_eq!(body["meta"]["total"], 1);
    })
    .await;
}

#[tokio::test]
#[serial]
async fn show_returns_post_with_comments() {
    request::<App, _, _>(|server, ctx| async move {
        let ann = user(&ctx.db, "Ann").await;
        let bob = user(&ctx.db, "Bob").await;
        let post = draft(&ctx.db, &ann, "Draft one").await;
        let first = comment(&ctx.db, &post, &bob, "First").await;
        comment(&ctx.db, &post, &ann, "Second").await;

        let res = server.get(&format!("/api/posts/{}", post.id)).await;
        res.assert_status_ok();
        let body: Value = res.json();
        assert_eq!(body["data"]["title"], "Draft one");
        assert!(body["data"]["published_at"].is_null());
        let bodies: Vec<&str> = body["data"]["comments"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| c["body"].as_str().unwrap())
            .collect();
        assert_eq!(bodies, ["First", "Second"]);
        assert_eq!(
            body["data"]["comments"][0],
            json!({ "id": first.id, "body": "First", "author": { "id": bob.id, "name": "Bob" } })
        );
    })
    .await;
}

#[tokio::test]
#[serial]
async fn show_missing_is_404() {
    request::<App, _, _>(|server, _ctx| async move {
        server.get("/api/posts/0").await.assert_status_not_found();
    })
    .await;
}

#[tokio::test]
#[serial]
async fn create_makes_post_with_slug_and_tags() {
    request::<App, _, _>(|server, ctx| async move {
        let ann = user(&ctx.db, "Ann").await;
        let res = server
            .post("/api/posts")
            .json(&json!({ "title": "Hello, World!", "content": "Body", "author_id": ann.id, "tags": ["rust", "web"], "publish": true }))
            .await;
        res.assert_status(axum::http::StatusCode::CREATED);
        let body: Value = res.json();
        assert_eq!(body["data"]["slug"], "hello-world");
        assert_eq!(body["data"]["tags"], json!(["rust", "web"]));
        assert!(!body["data"]["published_at"].is_null());
        assert_eq!(posts::Entity::published().count(&ctx.db).await.unwrap(), 1);
        assert_eq!(tags::Entity::find().count(&ctx.db).await.unwrap(), 2);
    })
    .await;
}

#[tokio::test]
#[serial]
async fn create_invalid_is_422_and_persists_nothing() {
    request::<App, _, _>(|server, ctx| async move {
        let ann = user(&ctx.db, "Ann").await;
        let res = server
            .post("/api/posts")
            .json(&json!({ "title": "", "content": "Body", "author_id": ann.id, "tags": ["ok"] }))
            .await;
        res.assert_status(axum::http::StatusCode::UNPROCESSABLE_ENTITY);
        let body: Value = res.json();
        assert!(body["errors"].as_object().unwrap().contains_key("title"));
        assert_eq!(posts::Entity::find().count(&ctx.db).await.unwrap(), 0);
        assert_eq!(tags::Entity::find().count(&ctx.db).await.unwrap(), 0);
    })
    .await;
}

#[tokio::test]
#[serial]
async fn update_changes_title_and_content() {
    request::<App, _, _>(|server, ctx| async move {
        let ann = user(&ctx.db, "Ann").await;
        let post = draft(&ctx.db, &ann, "Before").await;
        let res = server
            .patch(&format!("/api/posts/{}", post.id))
            .json(&json!({ "title": "After", "content": "New content" }))
            .await;
        res.assert_status_ok();
        assert_eq!(res.json::<Value>()["data"]["title"], "After");
        let saved = posts::Entity::find_by_id(post.id)
            .one(&ctx.db)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(saved.content, "New content");
    })
    .await;
}

#[tokio::test]
#[serial]
async fn delete_removes_post_and_comments() {
    request::<App, _, _>(|server, ctx| async move {
        let ann = user(&ctx.db, "Ann").await;
        let post = draft(&ctx.db, &ann, "Post").await;
        comment(&ctx.db, &post, &ann, "bye").await;
        server
            .delete(&format!("/api/posts/{}", post.id))
            .await
            .assert_status(axum::http::StatusCode::NO_CONTENT);
        assert_eq!(posts::Entity::find().count(&ctx.db).await.unwrap(), 0);
        assert_eq!(comments::Entity::find().count(&ctx.db).await.unwrap(), 0);
    })
    .await;
}

#[tokio::test]
#[serial]
async fn comment_create_bumps_comments_count() {
    request::<App, _, _>(|server, ctx| async move {
        let ann = user(&ctx.db, "Ann").await;
        let bob = user(&ctx.db, "Bob").await;
        let post = draft(&ctx.db, &ann, "Post").await;
        let res = server
            .post(&format!("/api/posts/{}/comments", post.id))
            .json(&json!({ "author_id": bob.id, "body": "Hi" }))
            .await;
        res.assert_status(axum::http::StatusCode::CREATED);
        let body: Value = res.json();
        assert_eq!(body["data"]["body"], "Hi");
        assert_eq!(
            body["data"]["author"],
            json!({ "id": bob.id, "name": "Bob" })
        );
        let saved = posts::Entity::find_by_id(post.id)
            .one(&ctx.db)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(saved.comments_count, 1);
    })
    .await;
}

#[tokio::test]
#[serial]
async fn comment_create_on_missing_post_is_404() {
    request::<App, _, _>(|server, ctx| async move {
        let ann = user(&ctx.db, "Ann").await;
        let res = server
            .post("/api/posts/0/comments")
            .json(&json!({ "author_id": ann.id, "body": "Hi" }))
            .await;
        res.assert_status_not_found();
    })
    .await;
}
