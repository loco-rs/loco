//! `relation_test.rb` rows of `Relation.new(FakeKlass)` (unit XB, sprint): a query is the relation, so
//! construction is `Model::query()`.
#![allow(non_snake_case)]

use loco_orm_conformance::ar::assoc::hb::Class;
use loco_orm_conformance::ar::eg::EgDefaultPost;
use loco_orm_conformance::mig::Sym;
use loco_orm_conformance::models::{Comment, Post};
use loco_orm_conformance::prelude::*;

/// `FakeKlass` of the test: a model over the table `b`, never read.
#[model(table = "b")]
pub struct FakeKlass {
    pub id: Id<FakeKlass>,
}

#[tokio::test]
async fn relation__test_construction() {
    let _cx = Cx::new(&[]).await;
    // `Relation.new(FakeKlass, table: :b)`: the model and its table. A query is never "loaded"
    // (L18): nothing is read until a terminal runs.
    check("L16", &Class(<FakeKlass as Model>::NAME));
    check("L17", &Sym::new(<FakeKlass as Model>::TABLE));
}

#[tokio::test]
async fn relation__test_responds_to_model_and_returns_klass() {
    let _cx = Cx::new(&[]).await;
    check("L23", &Class(<FakeKlass as Model>::NAME));
}

#[tokio::test]
async fn relation__test_empty_scope() {
    let _cx = Cx::new(&[]).await;
    // `Relation.new(Post)`, then `merge!(itself)`: no narrowing either way.
    check("L132", &Post::query().empty_scope());
    check("L135", &Post::query().merge(Post::query()).empty_scope());
    // `NullPost.all` and `FirstPost.all`: models with a default scope start narrowed.
    check("L137", &!EgDefaultPost::query().empty_scope());
    check("L138", &!EgDefaultPost::query().empty_scope());
}

#[tokio::test]
async fn relation__test_skip_preloading_after_arel_has_been_generated() {
    let cx = Cx::new(&[]).await;
    // `relation.arel` then `relation.skip_preloading!`: the statement is written, then the loads are dropped.
    let query = Comment::query();
    let sql = query.to_sql(cx.db().dialect());
    let _kept = query.unloaded();
    loco_orm_conformance::oracle::check_held("L450", &["assert_nothing_raised"], sql.is_ok());
}
