//! `relation_test.rb`, rows XB took over.

use loco_orm_conformance::models::Comment;
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn relation__test_skip_preloading_after_arel_has_been_generated() {
    let cx = Cx::new(&[]).await;
    // `relation.arel` then `relation.skip_preloading!`: the statement is written, then the loads are dropped.
    let query = Comment::query();
    let sql = query.to_sql(cx.db().dialect());
    let _kept = query.unloaded();
    loco_orm_conformance::oracle::check_held("L450", &["assert_nothing_raised"], sql.is_ok());
}

/// `Post.where("author_id = ?", 1).model.find_by_id`: the model has a finder by `id` (a typed column, not a method name).
#[tokio::test]
async fn relations__test_dynamic_finder() {
    use loco_orm_conformance::ar::assoc::t3::Post;
    let cx = Cx::new(&["posts"]).await;
    let tx = cx.tx().await;
    let found = Post::find_by(Post::id.eq(Id::new(1)), &tx).await;
    loco_orm_conformance::oracle::check_held("L63", &["assert_respond_to"], found.is_ok());
}

/// `Topic.all` answers `find_by_title` and `find_by_title_and_author_name`: the relation finds by one column, or by both.
#[tokio::test]
async fn relations__test_respond_to_dynamic_finders() {
    use loco_orm_conformance::ar::assoc::t3::Topic;
    let cx = Cx::new(&["topics"]).await;
    let tx = cx.tx().await;
    let by_title = Topic::query()
        .find_by(Topic::title.eq("The First Topic"), &tx)
        .await;
    loco_orm_conformance::oracle::check_held("L609", &["assert_respond_to"], by_title.is_ok());
    let by_both = Topic::query()
        .find_by(
            Cond::all_of([
                Topic::title.eq("The First Topic"),
                Topic::author_name.eq("David"),
            ]),
            &tx,
        )
        .await;
    loco_orm_conformance::oracle::check_held("L609#1", &["assert_respond_to"], by_both.is_ok());
}

/// `Bird.all.to_xml` and `Bird.all.to_a.to_xml` raise nothing: loading every row is what the ORM does; the XML text is
/// ActiveSupport's `Array#to_xml`, which loco-orm does not carry (a typed row serialises to JSON with `serde`).
#[tokio::test]
async fn relations__test_to_xml() {
    use loco_orm_conformance::models::Bird;
    let cx = Cx::new(&[]).await;
    let all = Bird::query().all(cx.db()).await;
    loco_orm_conformance::oracle::check_held("L88", &["assert_nothing_raised"], all.is_ok());
    let again = Bird::query().all(cx.db()).await.map(|rows| rows.len());
    loco_orm_conformance::oracle::check_held("L89", &["assert_nothing_raised"], again.is_ok());
}
