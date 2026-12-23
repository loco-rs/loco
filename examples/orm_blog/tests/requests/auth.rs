use serde_json::{json, Value};

use crate::support::{bearer, token, user};

#[tokio::test]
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
async fn writes_need_a_token() {
    crate::support::request(|server, ctx| async move {
        let ada = user("Ada").await;
        let res = server
            .post("/api/posts")
            .json(&json!({"title": "x", "body": "y"}))
            .await;
        assert_eq!(res.status_code(), 401);

        let (name, value) = bearer(&token(&ctx, &ada).await);
        let res = server
            .post("/api/posts")
            .add_header(name, value)
            .json(&json!({"title": "x", "body": "y"}))
            .await;
        assert_eq!(res.status_code(), 201);
    })
    .await;
}

#[tokio::test]
async fn a_signed_out_token_is_refused() {
    crate::support::request(|server, ctx| async move {
        let ada = user("Ada").await;
        let (name, value) = bearer(&token(&ctx, &ada).await);
        let (other_name, other) = bearer(&token(&ctx, &ada).await);
        let current = |n: &axum::http::HeaderName, v: &axum::http::HeaderValue| {
            server
                .get("/api/auth/current")
                .add_header(n.clone(), v.clone())
        };
        assert_eq!(current(&name, &value).await.status_code(), 200);

        let res = server
            .delete("/api/auth/logout")
            .add_header(name.clone(), value.clone())
            .await;
        assert_eq!(res.status_code(), 200);
        assert_eq!(current(&name, &value).await.status_code(), 401);
        // Only that session ended.
        assert_eq!(current(&other_name, &other).await.status_code(), 200);

        let res = server.delete("/api/auth/logout").await;
        assert_eq!(res.status_code(), 401);
    })
    .await;
}
