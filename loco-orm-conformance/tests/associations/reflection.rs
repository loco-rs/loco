//! `reflection_test.rb`: `DeprecatedReflectionsTest` (unit Z1, D131). `reflection.deprecated?` is
//! `RelationInfo::deprecated` of `RelationInfo::describe(Model::relation)`. A Rails `refute_predicate`
//! records the value of the *negation*, so a non-deprecated reflection checks `!info.deprecated`.
use loco_orm::load::RelationInfo;
use loco_orm_conformance::ar::assoc::z1::*;
use loco_orm_conformance::ar::dt::DtShComment;
use loco_orm_conformance::oracle::check_relation_sql;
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

// ---- unit DT (D235): query constraints ------------------------------------------------------------

/// `Sharded::Comment.reflect_on_association(:blog).foreign_key` is the column, the composite
/// `:blog_post` the columns in key order (`RelationInfo::foreign_key_columns`).
#[tokio::test]
async fn reflection__test_belongs_to_reflection_with_query_constraints_infers_correct_foreign_key() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let blog = RelationInfo::foreign_key_columns(DtShComment::blog);
    let blog_post = RelationInfo::foreign_key_columns(DtShComment::blog_post);
    check(
        "L696",
        &blog.iter().map(|c| c.name()).collect::<Vec<_>>().first().copied(),
    );
    check(
        "L697",
        &blog_post.iter().map(|c| c.name()).collect::<Vec<_>>(),
    );
}

// ---- unit DT (D235): has_many through a polymorphic source ----------------------------------------------

#[tokio::test]
async fn reflection__test_scope_chain_does_not_interfere_with_hmt_with_polymorphic_case_and_subclass_source() {
    use loco_orm_conformance::ar::dt::{DtHotel, DtMocktail};
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let hotel = DtHotel::new().create(&tx).await.unwrap();
    let designer = DtMocktail::new().create(&tx).await.unwrap();
    hotel.assoc(DtHotel::mocktail_designers).push(&designer, &tx).await.unwrap();
    check("L391", &hotel.related(DtHotel::mocktail_designers).count(&tx).await.unwrap());
    check("L392", &hotel.related(DtHotel::mocktail_designers).count(&tx).await.unwrap());
    check("L393", &hotel.related(DtHotel::chef_lists).count(&tx).await.unwrap());
    check("L394", &hotel.related(DtHotel::chef_lists).count(&tx).await.unwrap());
    hotel.assoc(DtHotel::mocktail_designers).replace(&[], &tx).await.unwrap();
    check("L398", &hotel.related(DtHotel::mocktail_designers).count(&tx).await.unwrap());
    check("L399", &hotel.related(DtHotel::mocktail_designers).count(&tx).await.unwrap());
    check("L400", &hotel.related(DtHotel::chef_lists).count(&tx).await.unwrap());
    check("L401", &hotel.related(DtHotel::chef_lists).count(&tx).await.unwrap());
}

#[tokio::test]
async fn reflection__test_scope_chain_does_not_interfere_with_hmt_with_polymorphic_and_subclass_source_2() {
    use crate::common::relation;
    use loco_orm_conformance::ar::dt::{DtAuthor, DtHardback};
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let author = DtAuthor::new().name("John Doe").create(&tx).await.unwrap();
    let hardback = DtHardback::new().create(&tx).await.unwrap();
    author.assoc(DtAuthor::best_hardbacks).push(&hardback, &tx).await.unwrap();
    let held = author.related(DtAuthor::best_hardbacks).order_by(DtHardback::id).all(&tx).await;
    check("L409", &relation("BestHardback", &held));
    let author = author.reload(&tx).await.unwrap();
    let held = author.related(DtAuthor::best_hardbacks).order_by(DtHardback::id).all(&tx).await;
    check("L410", &relation("BestHardback", &held));
    author.assoc(DtAuthor::best_hardbacks).replace(&[], &tx).await.unwrap();
    let held = author.related(DtAuthor::best_hardbacks).order_by(DtHardback::id).all(&tx).await;
    check("L414", &relation("BestHardback", &held));
    let author = author.reload(&tx).await.unwrap();
    let (_, sql) = capture(author.related(DtAuthor::best_hardbacks).all(&tx)).await;
    check_relation_sql("L415", &sql);
}
