//! `reflection_test.rb`: `DeprecatedReflectionsTest` (unit Z1, D131). `reflection.deprecated?` is
//! `RelationInfo::deprecated` of `RelationInfo::describe(Model::relation)`. A Rails `refute_predicate`
//! records the value of the *negation*, so a non-deprecated reflection checks `!info.deprecated`.
use loco_orm::load::RelationInfo;
use loco_orm_conformance::ar::assoc::z1::*;
use loco_orm_conformance::prelude::*;

fn not_deprecated(line: &str, info: RelationInfo) {
    check(line, &!info.deprecated);
}

fn deprecated(line: &str, info: RelationInfo) {
    check(line, &info.deprecated);
}

#[tokio::test]
async fn reflection__test_has_many() {
    let _cx = Cx::new(&[]).await;
    not_deprecated("L799#0", RelationInfo::describe(Author::posts));
    deprecated("L803#0", RelationInfo::describe(Author::deprecated_posts));
}

#[tokio::test]
async fn reflection__test_has_one() {
    let _cx = Cx::new(&[]).await;
    not_deprecated("L799#0", RelationInfo::describe(Author::post));
    deprecated("L803#0", RelationInfo::describe(Author::deprecated_post));
}

#[tokio::test]
async fn reflection__test_has_many_through() {
    let _cx = Cx::new(&[]).await;
    not_deprecated("L799#0", RelationInfo::describe(Author::comments));
    not_deprecated("L799#1", RelationInfo::describe(Author::deprecated_through));
    not_deprecated("L799#2", RelationInfo::describe(Author::deprecated_source));
    deprecated(
        "L803#0",
        RelationInfo::describe(Author::deprecated_has_many_through),
    );
    deprecated("L803#1", RelationInfo::describe(Author::deprecated_all));
}

#[tokio::test]
async fn reflection__test_has_one_through() {
    let _cx = Cx::new(&[]).await;
    not_deprecated("L799#0", RelationInfo::describe(Author::comment));
    not_deprecated(
        "L799#1",
        RelationInfo::describe(Author::deprecated_through1),
    );
    not_deprecated("L799#2", RelationInfo::describe(Author::deprecated_source1));
    deprecated(
        "L803#0",
        RelationInfo::describe(Author::deprecated_has_one_through),
    );
    deprecated("L803#1", RelationInfo::describe(Author::deprecated_all1));
}

#[tokio::test]
async fn reflection__test_belongs_to() {
    let _cx = Cx::new(&[]).await;
    not_deprecated("L799#0", RelationInfo::describe(Bulb::car));
    deprecated("L803#0", RelationInfo::describe(Bulb::deprecated_car));
}

#[tokio::test]
async fn reflection__test_has_and_belongs_to_many() {
    let _cx = Cx::new(&[]).await;
    not_deprecated("L799#0", RelationInfo::describe(Category::posts));
    deprecated("L803#0", RelationInfo::describe(Category::deprecated_posts));
}

#[tokio::test]
async fn reflection__test_human_name() {
    use loco_orm::messages::HumanName;
    use loco_orm_conformance::ar::va::Subscriber;
    use loco_orm_conformance::schema::p::PriceEstimate;
    let _cx = Cx::new(&[]).await;
    check("L49", &PriceEstimate::human_name());
    check("L50", &Subscriber::human_name());
}

#[tokio::test]
async fn reflection__test_human_name_for_column() {
    use loco_orm::messages::HumanColumn;
    use loco_orm_conformance::schema::t::Topic;
    let _cx = Cx::new(&[]).await;
    check("L97", &Topic::author_name.human_name());
}
