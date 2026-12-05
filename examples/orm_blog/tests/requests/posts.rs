use loco_rs::testing::prelude::*;
use orm_blog::app::App;
use serde_json::{json, Value};
use serial_test::serial;

use crate::support::{bearer, published, token, user};

#[tokio::test]
#[serial]
async fn lists_published_posts_newest_first() {
    request::<App, _, _>(|server, ctx| async move {
        let ada = user(&ctx.db, "Ada").await;
        published(&ctx.db, &ada, "First", &["rust"]).await;
        published(&ctx.db, &ada, "Second", &[]).await;

        let res = server.get("/api/posts").await;
        assert_eq!(res.status_code(), 200);
        let body: Value = res.json();
        assert_eq!(body["items"][0]["title"], "Second");
        assert_eq!(body["total_items"], 2);
        let _ = (json!(null), bearer(&token(&ctx, &ada)));
    })
    .await;
}
