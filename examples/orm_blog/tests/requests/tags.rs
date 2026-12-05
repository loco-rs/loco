use loco_rs::testing::prelude::*;
use orm_blog::app::App;
use serde_json::Value;
use serial_test::serial;

use crate::support::{draft, published, user};

#[tokio::test]
#[serial]
async fn tags_and_their_posts() {
    crate::support::request(|server, ctx| async move {
        let ada = user(&ctx.db, "Ada").await;
        published(&ctx.db, &ada, "One", &["rust", "orm"]).await;
        published(&ctx.db, &ada, "Two", &["rust"]).await;
        draft(&ctx.db, &ada, "Three", &["rust"]).await;

        let body: Value = server.get("/api/tags").await.json();
        let names: Vec<&str> = body
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["name"].as_str().unwrap())
            .collect();
        assert_eq!(names, ["orm", "rust"]);

        let body: Value = server.get("/api/tags/rust/posts").await.json();
        assert_eq!(body["total_items"], 2);
        assert_eq!(body["items"][0]["title"], "Two");
        let body: Value = server.get("/api/tags/orm/posts?page_size=1").await.json();
        assert_eq!(body["total_pages"], 1);

        assert_eq!(server.get("/api/tags/nope/posts").await.status_code(), 404);
    })
    .await;
}
