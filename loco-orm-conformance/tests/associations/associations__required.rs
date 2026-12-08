//! `associations/required_test.rb` (unit HY, D242): the two rows where nothing is required.
//! Whether a `belongs_to` is required is the type of its key column (`Id` or `Option<Id>`), so
//! the `required: true` rows are compile-fail probes; the tables are the test's own.

use loco_orm_conformance::ar::assoc::hy::{ReqChild, ReqParent};
use loco_orm_conformance::oracle::Dialect;
use loco_orm_conformance::prelude::*;

/// `setup`: `parents` and `children (parent_id)`.
async fn tables(cx: &Cx) {
    let key = match Dialect::current() {
        Dialect::Postgres => "bigserial PRIMARY KEY",
        _ => "integer PRIMARY KEY AUTOINCREMENT NOT NULL",
    };
    for sql in [
        format!("CREATE TABLE parents (id {key})"),
        format!("CREATE TABLE children (id {key}, parent_id integer)"),
    ] {
        loco_orm::raw::execute(&sql).run(cx.db()).await.unwrap();
    }
}

#[tokio::test]
async fn associations__required__test_belongs_to_associations_can_be_optional_by_default() {
    let cx = Cx::isolated(&[]).await;
    tables(&cx).await;
    // `model.new.save`: a child with no parent is written.
    let orphan = ReqChild::new().create(cx.db()).await;
    check("L36", &orphan.is_ok());
    // `model.new(parent: Parent.new).save`: a new parent and the child that points at it.
    let parent = ReqParent::new().create(cx.db()).await.unwrap();
    let adopted = ReqChild::new()
        .parent_id(Some(parent.id))
        .create(cx.db())
        .await;
    check("L37", &adopted.is_ok());
}

#[tokio::test]
async fn associations__required__test_has_one_associations_are_not_required_by_default() {
    let cx = Cx::isolated(&[]).await;
    tables(&cx).await;
    // `model.new.save`: a parent with no child is written.
    let childless = ReqParent::new().create(cx.db()).await;
    check("L81", &childless.is_ok());
    // `model.new(child: Child.new).save`.
    let with_child = Graph::create(ReqParent::new())
        .has_one(ReqParent::child, ReqChild::new())
        .save(cx.db())
        .await;
    check("L82", &with_child.is_ok());
}
