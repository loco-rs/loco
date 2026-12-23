use serde_json::Value;

use crate::support::{draft, published, user};

#[tokio::test]
async fn tags_and_their_posts() {
    crate::support::request(|server, _ctx| async move {
        let ada = user("Ada").await;
        published(&ada, "One", &["rust", "orm"]).await;
        published(&ada, "Two", &["rust"]).await;
        draft(&ada, "Three", &["rust"]).await;

        let body: Value = server.get("/api/tags").await.json();
        let names: Vec<&str> = body
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["name"].as_str().unwrap())
            .collect();
        assert_eq!(names, ["orm", "rust"]);

        let body: Value = server.get("/api/tags/rust/posts").await.json();
        assert_eq!(body["pagination"]["total_items"], 2);
        assert_eq!(body["results"][0]["title"], "Two");
        let body: Value = server.get("/api/tags/orm/posts?page_size=1").await.json();
        assert_eq!(body["pagination"]["total_pages"], 1);

        assert_eq!(server.get("/api/tags/nope/posts").await.status_code(), 404);
    })
    .await;
}
