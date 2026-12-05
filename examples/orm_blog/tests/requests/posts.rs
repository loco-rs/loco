use insta::assert_json_snapshot;
use loco_rs::testing::prelude::*;
use orm_blog::app::App;
use serde_json::{json, Value};
use serial_test::serial;

use crate::support::{bearer, draft, published, token, user};

macro_rules! redacted {
    ($value:expr, $name:expr) => {
        assert_json_snapshot!($name, $value, {
            ".**.id" => "[id]",
            ".**.created_at" => "[ts]",
            ".**.updated_at" => "[ts]",
            ".**.published_at" => "[ts]",
        })
    };
}

#[tokio::test]
#[serial]
async fn index_is_published_only_newest_first_and_paginated() {
    crate::support::request(|server, ctx| async move {
        let ada = user(&ctx.db, "Ada").await;
        let grace = user(&ctx.db, "Grace").await;
        published(&ctx.db, &ada, "First", &["rust"]).await;
        draft(&ctx.db, &ada, "Hidden", &[]).await;
        published(&ctx.db, &grace, "Second", &["rust", "orm"]).await;

        let body: Value = server.get("/api/posts").await.json();
        assert_eq!(body["total_items"], 2);
        assert_eq!(body["items"][0]["title"], "Second");
        assert_eq!(body["items"][1]["title"], "First");
        redacted!(body, "index");

        // Filters.
        let body: Value = server.get("/api/posts?tag=orm").await.json();
        assert_eq!(body["total_items"], 1);
        let author = ada.id.into_inner();
        let body: Value = server
            .get(&format!("/api/posts?author={author}"))
            .await
            .json();
        assert_eq!(body["items"][0]["title"], "First");

        // Paging: one per page, second page, then past the end.
        let body: Value = server.get("/api/posts?page=2&page_size=1").await.json();
        assert_eq!(body["items"][0]["title"], "First");
        assert_eq!(body["total_pages"], 2);
        let body: Value = server.get("/api/posts?page=9&page_size=1").await.json();
        assert_eq!(body["items"].as_array().unwrap().len(), 0);
        assert_eq!(body["total_items"], 2);

        // Page 0 and an empty table.
        let res = server.get("/api/posts?page=0").await;
        assert_eq!(res.status_code(), 422);
        assert!(res.json::<Value>()["errors"]["page"].is_array());
    })
    .await;
}

#[tokio::test]
#[serial]
async fn show_has_author_tags_and_approved_comments_only() {
    crate::support::request(|server, ctx| async move {
        let ada = user(&ctx.db, "Ada").await;
        let bob = user(&ctx.db, "Bob").await;
        let post = published(&ctx.db, &ada, "Typed Queries", &["rust"]).await;
        let shown = orm_blog::models::comments::Comment::add(&post, &bob, "approved one", &ctx.db)
            .await
            .unwrap();
        shown.approve(&ctx.db).await.unwrap();
        orm_blog::models::comments::Comment::add(&post, &bob, "pending", &ctx.db)
            .await
            .unwrap();

        let res = server.get("/api/posts/typed-queries").await;
        assert_eq!(res.status_code(), 200);
        let body: Value = res.json();
        assert_eq!(body["comments_count"], 2);
        assert_eq!(body["comments"].as_array().unwrap().len(), 1);
        assert_eq!(body["comments"][0]["author"]["name"], "Bob");
        redacted!(body, "show");

        assert_eq!(server.get("/api/posts/nope").await.status_code(), 404);
    })
    .await;
}

#[tokio::test]
#[serial]
async fn create_update_publish_delete() {
    crate::support::request(|server, ctx| async move {
        let ada = user(&ctx.db, "Ada").await;
        let bob = user(&ctx.db, "Bob").await;
        let (n, v) = bearer(&token(&ctx, &ada));

        // Create with tags; slug comes from the title, a repeat gets a suffix.
        let res = server
            .post("/api/posts")
            .add_header(n.clone(), v.clone())
            .json(&json!({"title": "Hello, World!", "body": "a b c", "tags": ["Rust", "orm", "rust"]}))
            .await;
        assert_eq!(res.status_code(), 201);
        let body: Value = res.json();
        assert_eq!(body["slug"], "hello-world");
        assert_eq!(body["status"], "draft");
        assert_eq!(body["tags"].as_array().unwrap().len(), 2);
        redacted!(body.clone(), "create");
        let id = body["id"].as_i64().unwrap();
        let again: Value = server
            .post("/api/posts")
            .add_header(n.clone(), v.clone())
            .json(&json!({"title": "Hello, World!", "body": "x"}))
            .await
            .json();
        assert_eq!(again["slug"], "hello-world-2");

        // An empty title is a validation error.
        let res = server
            .post("/api/posts")
            .add_header(n.clone(), v.clone())
            .json(&json!({"title": "", "body": "x"}))
            .await;
        assert_eq!(res.status_code(), 422);

        // Patch: only the given fields change, tags are replaced.
        let res = server
            .patch(&format!("/api/posts/{id}"))
            .add_header(n.clone(), v.clone())
            .json(&json!({"title": "Hello again", "tags": ["go"]}))
            .await;
        assert_eq!(res.status_code(), 200);
        let body: Value = res.json();
        assert_eq!(body["title"], "Hello again");
        assert_eq!(body["slug"], "hello-world");
        assert_eq!(body["tags"][0]["slug"], "go");

        // Somebody else cannot.
        let (bn, bv) = bearer(&token(&ctx, &bob));
        let res = server
            .patch(&format!("/api/posts/{id}"))
            .add_header(bn.clone(), bv.clone())
            .json(&json!({"title": "mine now"}))
            .await;
        assert_eq!(res.status_code(), 403);
        let res = server.delete(&format!("/api/posts/{id}")).add_header(bn, bv).await;
        assert_eq!(res.status_code(), 403);

        // Publish runs the worker (in the foreground in tests): reading time is set.
        let res = server
            .post(&format!("/api/posts/{id}/publish"))
            .add_header(n.clone(), v.clone())
            .await;
        assert_eq!(res.status_code(), 200);
        let body: Value = res.json();
        assert_eq!(body["status"], "published");
        assert!(body["published_at"].is_string());
        let shown: Value = server.get("/api/posts/hello-world").await.json();
        assert_eq!(shown["reading_minutes"], 1);

        // Delete.
        let res = server.delete(&format!("/api/posts/{id}")).add_header(n, v).await;
        assert_eq!(res.status_code(), 200);
        assert_eq!(server.get("/api/posts/hello-world").await.status_code(), 404);
    })
    .await;
}

#[tokio::test]
#[serial]
async fn author_stats_group_by_status() {
    crate::support::request(|server, ctx| async move {
        let ada = user(&ctx.db, "Ada").await;
        let bob = user(&ctx.db, "Bob").await;
        let one = published(&ctx.db, &ada, "One", &[]).await;
        published(&ctx.db, &ada, "Two", &[]).await;
        draft(&ctx.db, &ada, "Three", &[]).await;
        orm_blog::models::comments::Comment::add(&one, &bob, "hi", &ctx.db)
            .await
            .unwrap();

        let id = ada.id.into_inner();
        let body: Value = server.get(&format!("/api/authors/{id}/stats")).await.json();
        assert_eq!(body["published"], 2);
        assert_eq!(body["drafts"], 1);
        assert_eq!(body["comments_received"], 1);
        redacted!(body, "stats");

        assert_eq!(
            server.get("/api/authors/999999/stats").await.status_code(),
            404
        );
    })
    .await;
}

#[tokio::test]
#[serial]
async fn drafts_are_visible_to_their_author_only() {
    crate::support::request(|server, ctx| async move {
        let ada = user(&ctx.db, "Ada").await;
        let bob = user(&ctx.db, "Bob").await;
        draft(&ctx.db, &ada, "Secret", &[]).await;

        assert_eq!(server.get("/api/posts/secret").await.status_code(), 404);
        let (n, v) = bearer(&token(&ctx, &bob));
        assert_eq!(
            server
                .get("/api/posts/secret")
                .add_header(n, v)
                .await
                .status_code(),
            404
        );
        let (n, v) = bearer(&token(&ctx, &ada));
        let res = server.get("/api/posts/secret").add_header(n, v).await;
        assert_eq!(res.status_code(), 200);
        assert_eq!(res.json::<Value>()["status"], "draft");
        // And never in the index.
        assert_eq!(
            server.get("/api/posts").await.json::<Value>()["total_items"],
            0
        );
    })
    .await;
}
