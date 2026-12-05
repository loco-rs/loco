use loco_rs::testing::prelude::*;
use orm_blog::app::App;
use serde_json::{json, Value};
use serial_test::serial;

use crate::support::{bearer, published, token, user};

#[tokio::test]
#[serial]
async fn comment_then_approve() {
    crate::support::request(|server, ctx| async move {
        let ada = user(&ctx.db, "Ada").await;
        let bob = user(&ctx.db, "Bob").await;
        let post = published(&ctx.db, &ada, "Moderation", &[]).await;
        let pid = post.id.into_inner();

        let (bn, bv) = bearer(&token(&ctx, &bob));
        let res = server
            .post(&format!("/api/posts/{pid}/comments"))
            .add_header(bn.clone(), bv.clone())
            .json(&json!({"body": "first!"}))
            .await;
        assert_eq!(res.status_code(), 201);
        let body: Value = res.json();
        assert_eq!(body["approved"], false);
        let cid = body["id"].as_i64().unwrap();

        // Not visible until approved; the counter cache counts it anyway.
        let shown: Value = server.get("/api/posts/moderation").await.json();
        assert_eq!(shown["comments"].as_array().unwrap().len(), 0);
        assert_eq!(shown["comments_count"], 1);

        // Bob cannot approve his own comment; Ada can.
        let res = server
            .post(&format!("/api/comments/{cid}/approve"))
            .add_header(bn, bv)
            .await;
        assert_eq!(res.status_code(), 403);
        let (an, av) = bearer(&token(&ctx, &ada));
        let res = server
            .post(&format!("/api/comments/{cid}/approve"))
            .add_header(an, av)
            .await;
        assert_eq!(res.status_code(), 200);
        // The response names the comment's author (Bob), not the moderator (Ada).
        assert_eq!(res.json::<Value>()["author"]["name"], "Bob");
        let shown: Value = server.get("/api/posts/moderation").await.json();
        assert_eq!(shown["comments"][0]["body"], "first!");

        // A comment on nothing is a 404.
        let (bn, bv) = bearer(&token(&ctx, &bob));
        let res = server
            .post("/api/posts/424242/comments")
            .add_header(bn, bv)
            .json(&json!({"body": "lost"}))
            .await;
        assert_eq!(res.status_code(), 404);
    })
    .await;
}
