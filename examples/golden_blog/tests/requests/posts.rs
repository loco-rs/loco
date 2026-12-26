use blog::{
    app::App,
    models::{post::Post, user::User},
};
use loco_rs::testing::prelude::*;
use serde_json::{json, Value};

#[tokio::test]
async fn an_update_is_mailed_to_each_commenter() -> loco_rs::Result<()> {
    let mut app = boot_test::<App>().await?; // new: in a transaction, rolled back at the end
    let ann = app.fixture::<User>("ann").await?; // new: users(:ann)
    let post = app.fixture::<Post>("hello").await?; // new

    sign_in(&mut app.request, &app.ctx, ann.id.to_string()).await?;
    let body = json!({ "title": "Hello again", "body": "Second" });
    let res = app
        .request
        .patch(&format!("/api/posts/{}", post.id))
        .json(&body)
        .await;

    res.assert_status_ok();
    assert_eq!(res.json::<Value>()["title"], "Hello again");
    assert_eq!(app.ctx.mailer.deliveries().count, 1); // new
    Ok(())
}
