//! `finder_test.rb`, `finder_respond_to_test.rb`, `relations_test.rb`, `named_scoping_test.rb`:
//! the remaining dynamic-finder / `respond_to?` / `method_missing` rows (D1007, were `na(R02)`).
//!
//! A finder is a typed constant on the model (`Topic::title`), so "responds to `find_by_title`" is
//! a compile-time fact; each port runs the finder the Ruby test only asked about, and records
//! that it works (`true`).

use chrono::{Duration, Utc};
use loco_orm_conformance::ar::assoc::r1::Post;
use loco_orm_conformance::ar::assoc::t3::Topic;
use loco_orm_conformance::prelude::*;

/// `Topic` with its `scope :by_lifo, -> { where(author_name: "lifo") }`.
#[model(table_name = "topics")]
pub struct LifoTopic {
    pub id: Id<LifoTopic>,
    pub author_name: Option<String>,
}

#[scopes]
impl LifoTopic {
    #[scope]
    pub fn by_lifo(q: Query<Self>) -> Query<Self> {
        q.filter(Self::author_name.eq("lifo"))
    }
}

#[tokio::test]
async fn finder_respond_to__test_should_respond_to_find_by_one_attribute_before_caching() {
    let cx = Cx::new(&["topics"]).await;
    let tx = cx.tx().await;
    check(
        "L27",
        &Topic::find_by(Topic::title.eq("The First Topic"))
            .on(&tx)
            .await
            .is_ok(),
    );
}

#[tokio::test]
async fn finder_respond_to__test_should_respond_to_find_by_with_bang() {
    let cx = Cx::new(&["topics"]).await;
    let tx = cx.tx().await;
    check(
        "L32",
        &Topic::find_by(Topic::title.eq("The First Topic"))
            .on(&tx)
            .await
            .required()
            .is_ok(),
    );
}

#[tokio::test]
async fn finder_respond_to__test_should_respond_to_find_by_two_attributes() {
    let cx = Cx::new(&["topics"]).await;
    let tx = cx.tx().await;
    check(
        "L37",
        &Topic::find_by(Topic::title.eq("The First Topic") & Topic::author_name.eq("David"))
            .on(&tx)
            .await
            .is_ok(),
    );
}

#[tokio::test]
async fn finder_respond_to__test_should_respond_to_find_all_by_an_aliased_attribute() {
    use loco_orm_conformance::ar::assoc::q3::AliasedTopic;
    let cx = Cx::new(&["topics"]).await;
    let tx = cx.tx().await;
    check(
        "L42",
        &AliasedTopic::find_by(AliasedTopic::heading.eq("The First Topic"))
            .on(&tx)
            .await
            .is_ok(),
    );
}

#[tokio::test]
async fn relations__test_dynamic_finder() {
    let cx = Cx::new(&["posts"]).await;
    let tx = cx.tx().await;
    // `Post.where("author_id = ?", 1).model.find_by_id`: the relation's model is `Post`.
    let found = Post::filter(Post::author_id.eq(Id::new(1)))
        .find_by(Post::id.eq(Id::new(1)))
        .on(&tx)
        .await;
    check("L63", &found.is_ok());
}

#[tokio::test]
async fn relations__test_respond_to_dynamic_finders() {
    let cx = Cx::new(&["topics"]).await;
    let tx = cx.tx().await;
    let one = Topic::query()
        .find_by(Topic::title.eq("The First Topic"))
        .on(&tx)
        .await;
    check("L609", &one.is_ok());
    let two = Topic::query()
        .find_by(Topic::title.eq("The First Topic") & Topic::author_name.eq("David"))
        .on(&tx)
        .await;
    check("L609", &two.is_ok());
}

#[tokio::test]
async fn relations__test_respond_to_class_methods_and_scopes() {
    let cx = Cx::new(&["topics"]).await;
    let tx = cx.tx().await;
    // `Topic.all.by_lifo`: a scope called on a relation.
    LifoTopic::new()
        .set(LifoTopic::author_name, "lifo")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let by_lifo = LifoTopic::query().by_lifo().all().on(&tx).await.unwrap();
    check("L614", &(by_lifo.len() == 1));
}

#[tokio::test]
async fn scoping__named_scoping__test_method_missing_priority_when_delegating() {
    let cx = Cx::new(&["topics"]).await;
    let tx = cx.tx().await;
    let now = Utc::now().naive_utc();
    let since = || Topic::written_on.ge(now - Duration::days(1));
    let to = || Topic::written_on.le(now);
    // `klazz.to.since.to_a == klazz.since.to.to_a`: the scopes commute.
    let a = Topic::filter(to())
        .filter(since())
        .order(Topic::id.asc())
        .all()
        .on(&tx)
        .await
        .unwrap();
    let second = Topic::filter(since())
        .filter(to())
        .order(Topic::id.asc())
        .all()
        .on(&tx)
        .await
        .unwrap();
    // The Ruby test has one assertion (L64: the two orders commute); the oracle records it
    // once, so check it once and compare the two orders directly.
    check("L64", &a);
    let ids = |rows: &[Topic]| rows.iter().map(|t| t.id).collect::<Vec<_>>();
    if ids(&a) != ids(&second) {
        panic!("the scopes commute: {:?} vs {:?}", ids(&a), ids(&second));
    }
}
