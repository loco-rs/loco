use loco_rs::testing::prelude::*;
use orm_blog::app::App;
use serde_json::{json, Value};
use serial_test::serial;

use crate::support::{bearer, token, user};

#[tokio::test]
#[serial]
async fn register_login_and_current() {
    crate::support::request(|server, _ctx| async move {
        let payload = json!({"name": "Ada", "email": "ada@example.com", "password": "12341234"});
        let res = server.post("/api/auth/register").json(&payload).await;
        assert_eq!(res.status_code(), 201);

        // The same email again: the unique validation answers 422.
        let res = server.post("/api/auth/register").json(&payload).await;
        assert_eq!(res.status_code(), 422);

        let res = server
            .post("/api/auth/login")
            .json(&json!({"email": "ada@example.com", "password": "12341234"}))
            .await;
        assert_eq!(res.status_code(), 200);
        let token = res.json::<Value>()["token"].as_str().unwrap().to_string();

        let (name, value) = bearer(&token);
        let res = server
            .get("/api/auth/current")
            .add_header(name, value)
            .await;
        assert_eq!(res.status_code(), 200);
        assert_eq!(res.json::<Value>()["email"], "ada@example.com");

        let res = server
            .post("/api/auth/login")
            .json(&json!({"email": "ada@example.com", "password": "nope"}))
            .await;
        assert_eq!(res.status_code(), 401);
    })
    .await;
}

#[tokio::test]
#[serial]
async fn short_name_is_unprocessable() {
    crate::support::request(|server, _ctx| async move {
        let res = server
            .post("/api/auth/register")
            .json(&json!({"name": "A", "email": "a@example.com", "password": "12341234"}))
            .await;
        assert_eq!(res.status_code(), 422);
        assert!(res.json::<Value>()["errors"]["name"].is_array());
    })
    .await;
}

#[tokio::test]
#[serial]
async fn writes_need_a_token() {
    crate::support::request(|server, ctx| async move {
        let ada = user(&ctx.db, "Ada").await;
        let res = server
            .post("/api/posts")
            .json(&json!({"title": "x", "body": "y"}))
            .await;
        assert_eq!(res.status_code(), 401);

        let (name, value) = bearer(&token(&ctx, &ada));
        let res = server
            .post("/api/posts")
            .add_header(name, value)
            .json(&json!({"title": "x", "body": "y"}))
            .await;
        assert_eq!(res.status_code(), 201);
    })
    .await;
}
