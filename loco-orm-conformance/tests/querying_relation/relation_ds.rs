//! Unit DS (D217): the relation rows of the default-scope, `create_with` and `unscope` families
//! that wait on a framework limit (GAPS-PP.md, slugs in each stub).
#![allow(non_snake_case)]

use loco_orm_conformance::ar::assoc::cw::{CwDeveloper, CwProject, CwProjectParams};
use loco_orm_conformance::ar::assoc::q3::Relation;
use loco_orm_conformance::ar::assoc::r5::RDeveloper;
use loco_orm_conformance::ar::sc::{DeveloperFilteredOnJoins, StarSelect};
use loco_orm_conformance::models::Developer;
use loco_orm_conformance::prelude::*;

/// `fixtures :developers, :projects, :developers_projects`.
const JOIN_FIXTURES: &[&str] = &["developers", "projects", "developers_projects"];

#[tokio::test]
async fn scoping__relation_scoping__test_default_scope_filters_on_joins() {
    let cx = Cx::new(JOIN_FIXTURES).await;
    let tx = cx.tx().await;
    let count = DeveloperFilteredOnJoins::query()
        .count()
        .on(&tx)
        .await
        .unwrap();
    check("L274", &count);
    let first = DeveloperFilteredOnJoins::query()
        .first()
        .on(&tx)
        .await
        .unwrap();
    check("L275", &first.map(StarSelect));
}

#[tokio::test]
async fn scoping__relation_scoping__test_update_all_default_scope_filters_on_joins() {
    let cx = Cx::new(JOIN_FIXTURES).await;
    let tx = cx.tx().await;
    DeveloperFilteredOnJoins::query()
        .change()
        .set(DeveloperFilteredOnJoins::salary, Some(65000))
        .update_all()
        .on(&tx)
        .await
        .unwrap();
    let david = Developer::find(Id::new(1)).on(&tx).await.unwrap();
    check("L280", &david.salary);
    let jamis = Developer::find(Id::new(2)).on(&tx).await.unwrap();
    check("L283", &jamis.salary);
}

#[tokio::test]
async fn scoping__relation_scoping__test_delete_all_default_scope_filters_on_joins() {
    let cx = Cx::new(JOIN_FIXTURES).await;
    let tx = cx.tx().await;
    let before = DeveloperFilteredOnJoins::query()
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L287", &Relation("DeveloperFilteredOnJoins", before));
    DeveloperFilteredOnJoins::query()
        .delete_all()
        .on(&tx)
        .await
        .unwrap();
    let after = DeveloperFilteredOnJoins::query()
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L291", &Relation("DeveloperFilteredOnJoins", after));
    let others = RDeveloper::query()
        .order(RDeveloper::id.asc())
        .all()
        .on(&tx)
        .await
        .unwrap();
    check(
        "L292",
        &Relation("Developer", others.into_iter().map(StarSelect).collect()),
    );
}

#[tokio::test]
async fn scoping__default_scoping__test_create_with_nested_attributes() {
    let cx = Cx::new(JOIN_FIXTURES).await;
    let tx = cx.tx().await;
    // `Developer.create_with(projects_attributes: [{ name: "p1" }]).scoping { Developer.create!(name: "Aaron") }`.
    // `create_with_nested` answers a write builder, not a query a `scoping()` can hold: the create is asked of it.
    let before = CwProject::query().count().on(&tx).await.unwrap();
    let params: Vec<CwProjectParams> = serde_json::from_str(r#"[{"name": "p1"}]"#).unwrap();
    CwDeveloper::query()
        .create_with_nested(CwDeveloper::projects, params)
        .create(CwDeveloper::new().set(CwDeveloper::name, "Aaron"))
        .on(&tx)
        .await
        .unwrap();
    let after = CwProject::query().count().on(&tx).await.unwrap();
    check("L558/1:assert_equal", &(after - before));
}

// ---- ported rows ---------------------------------------------------------------------------------

use loco_orm_conformance::ar::ds::{AnonymousExtension, DsTopic};

/// `fixtures :posts, :comments` (`null_relation_test.rb:11`).
const NULL_FIXTURES: &[&str] = &["topics"];

#[tokio::test]
async fn null_relation__test_none_chainable_to_existing_scope_extension_method() {
    let cx = Cx::new(NULL_FIXTURES).await;
    let tx = cx.tx().await;
    // `Topic.anonymous_extension.none.one`: the extension method still answers on the empty
    // relation, and nothing is sent.
    let (answer, sql) = Box::pin(capture(async {
        let none = DsTopic::query().none();
        let answer = none.anonymous_one();
        none.all().on(&tx).await.map(|rows| (answer, rows.len()))
    }))
    .await;
    let (answer, rows) = answer.unwrap();
    check("L29", &sql.statements.len());
    check("L29/0:assert_equal", &answer);
    check("L29/3:assert_equal", &rows);
}

#[tokio::test]
async fn dup__test_dup_with_default_scope() {
    let _cx = Cx::new(NULL_FIXTURES).await;
    // `Topic.default_scopes = [where(approved: true)]; Topic.new(approved: false).dup.approved?`:
    // a copy keeps the value the draft was given, not the default scope's.
    let topic = DsTopic::new().set(DsTopic::approved, false);
    let duped = DsTopic::query().build(topic.clone());
    check("L172", &duped.get(DsTopic::approved));
}

/// `Comment::OopsExtension` as a mark on the query.
struct Oops;
impl Extension for Oops {
    const NAME: &'static str = "OopsExtension";
}

#[tokio::test]
async fn scoping__named_scoping__test_model_class_should_respond_to_extending() {
    use loco_orm_conformance::ar::assoc::f1::Comment as F1Comment;
    use loco_orm_conformance::ar::assoc::hb::OopsExtension;
    let cx = Cx::new(&["comments"]).await;
    let tx = cx.tx().await;
    // `assert_raises(OopsError) { Comment.unscoped.oops_comments.destroy_all }`. An extension is a trait on the query, and
    // a trait method does not replace a method of `Query`, so the module's `destroy_all` is reached through the relation
    // `extending` hands back; that the marked query runs it by itself is not checked.
    let comments = F1Comment::unscoped().extending::<Oops>();
    let before = F1Comment::unscoped().count().on(&tx).await.unwrap();
    let extended = comments.is_extended_by::<Oops>();
    let outcome = OopsExtension::extending(comments).destroy_all(&tx).await;
    let after = F1Comment::unscoped().count().on(&tx).await.unwrap();
    check_err("L600#0", &outcome);
    check_held(
        "L600#0",
        &["assert_raises"],
        extended && before == after && before > 0,
    );
}
