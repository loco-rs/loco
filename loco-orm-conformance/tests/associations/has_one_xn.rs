//! `associations/has_one_associations_test.rb` rows taken over in the sprint (unit XN, D1970).
use loco_orm_conformance::ar::assoc::e4::PostAuthor;
use loco_orm_conformance::ar::assoc::f1::Post;
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn associations__has_one_associations__test_has_one_loading_for_new_record() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    Post::new()
        .author_id(Some(Id::new(42)))
        .title("foo")
        .body("bar")
        .create(&tx)
        .await
        .unwrap();
    // `Author.new(id: 42)`: an owner that is not stored, whose key is the one the post refers to.
    let author = PostAuthor {
        id: Id::new(42),
        name: String::new(),
    };
    let found = author
        .related(PostAuthor::post)
        .first(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L775", &found);
}
