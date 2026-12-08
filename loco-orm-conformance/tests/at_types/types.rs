//! `types_test.rb`.
use loco_orm_conformance::models::Post;
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn types__test_attributes_which_are_invalid_for_database_can_still_be_reassigned() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    // Rails: an attribute whose type raises on `serialize` can be assigned twice, because
    // assignment does not serialize. A changeset holds typed values and is serialized only
    // by `update`: assigning a field twice keeps the second value.
    let post = Post::new()
        .title("title")
        .body("body")
        .create(&tx)
        .await
        .unwrap_or_else(|e| panic!("create: {e}"));
    let change = post.change().title("foo").title("bar");
    check("L22", &change.attribute(Post::title));
}
