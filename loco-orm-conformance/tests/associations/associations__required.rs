//! `associations/required_test.rb` (D242, D4050); the tables are the test's own.
//! A `belongs_to` is required by the type of its key (`Id`, not `Option<Id>`), or, where the column
//! can be NULL, by `required`. The second is checked when the record is saved, as in Rails.

use loco_orm_conformance::ar::assoc::hy::{ReqChild, ReqMustChild, ReqParent};
use loco_orm_conformance::oracle::Dialect;
use loco_orm_conformance::prelude::*;

/// `setup`: `parents` and `children (parent_id)`.
async fn tables(cx: &Cx) {
    let key = match Dialect::current() {
        Dialect::Postgres => "bigserial PRIMARY KEY",
        Dialect::Sqlite => "integer PRIMARY KEY AUTOINCREMENT NOT NULL",
    };
    for sql in [
        format!("CREATE TABLE parents (id {key})"),
        format!("CREATE TABLE children (id {key}, parent_id integer)"),
    ] {
        loco_orm::raw::execute(&sql)
            .run()
            .on(cx.db())
            .await
            .unwrap();
    }
}

#[tokio::test]
async fn associations__required__test_belongs_to_associations_can_be_optional_by_default() {
    let cx = Cx::isolated(&[]).await;
    tables(&cx).await;
    // `model.new.save`: a child with no parent is written.
    let orphan = ReqChild::new().create().on(cx.db()).await;
    check("L36", &orphan.is_ok());
    // `model.new(parent: Parent.new).save`: a new parent and the child that points at it.
    let parent = ReqParent::new().create().on(cx.db()).await.unwrap();
    let adopted = ReqChild::new()
        .set(ReqChild::parent_id, Some(parent.id))
        .create()
        .on(cx.db())
        .await;
    check("L37", &adopted.is_ok());
}

#[tokio::test]
async fn associations__required__test_has_one_associations_are_not_required_by_default() {
    let cx = Cx::isolated(&[]).await;
    tables(&cx).await;
    // `model.new.save`: a parent with no child is written.
    let childless = ReqParent::new().create().on(cx.db()).await;
    check("L81", &childless.is_ok());
    // `model.new(child: Child.new).save`.
    let with_child = Graph::create(ReqParent::new())
        .has_one(ReqParent::child, ReqChild::new())
        .save()
        .on(cx.db())
        .await;
    check("L82", &with_child.is_ok());
}

#[tokio::test]
async fn associations__required__test_required_has_one_associations_have_presence_validated() {
    use loco_orm_conformance::ar::assoc::hy::{ReqOneChild, ReqOneParent};
    let cx = Cx::isolated(&[]).await;
    tables(&cx).await;
    // `record = model.new; assert_not record.save`.
    let saved = ReqOneParent::new().create().on(cx.db()).await;
    check("L92", &saved.is_ok());
    let errors = match saved {
        Err(loco_orm::Error::Validation(errors)) => errors,
        other => panic!("expected a validation error, got {other:?}"),
    };
    check("L93", &errors.full_messages());
    // `record.child = Child.new; assert record.save`.
    let with_child = Graph::create(ReqOneParent::new())
        .has_one(ReqOneParent::child, ReqOneChild::new())
        .save()
        .on(cx.db())
        .await;
    check("L96", &with_child.is_ok());
}

#[tokio::test]
async fn associations__required__test_required_has_one_associations_have_a_correct_error_message() {
    use loco_orm_conformance::ar::assoc::hy::ReqOneParent;
    let cx = Cx::isolated(&[]).await;
    tables(&cx).await;
    let errors = match ReqOneParent::new().create().on(cx.db()).await {
        Err(loco_orm::Error::Validation(errors)) => errors,
        other => panic!("expected a validation error, got {other:?}"),
    };
    check("L106", &errors.full_messages());
}

#[tokio::test]
async fn associations__required__test_required_belongs_to_associations_have_presence_validated() {
    let cx = Cx::isolated(&[]).await;
    tables(&cx).await;
    // `record = model.new; assert_not record.save`.
    let saved = ReqMustChild::new().create().on(cx.db()).await;
    check("L49", &saved.is_ok());
    let errors = match saved {
        Err(loco_orm::Error::Validation(errors)) => errors,
        other => panic!("expected a validation error, got {other:?}"),
    };
    check("L50", &errors.full_messages());
    // `record.parent = Parent.new; assert record.save`.
    let adopted = Graph::create(ReqMustChild::new())
        .belongs_to(ReqMustChild::parent, ReqParent::new())
        .save()
        .on(cx.db())
        .await;
    check("L53", &adopted.is_ok());
}

#[tokio::test]
async fn associations__required__test_belongs_to_associations_can_be_required_by_default() {
    let cx = Cx::isolated(&[]).await;
    tables(&cx).await;
    // `record = model.new; assert_not record.save`.
    let saved = ReqMustChild::new().create().on(cx.db()).await;
    check("L66", &saved.is_ok());
    let errors = match saved {
        Err(loco_orm::Error::Validation(errors)) => errors,
        other => panic!("expected a validation error, got {other:?}"),
    };
    check("L67", &errors.full_messages());
    // `record.parent = Parent.new; assert record.save`.
    let adopted = Graph::create(ReqMustChild::new())
        .belongs_to(ReqMustChild::parent, ReqParent::new())
        .save()
        .on(cx.db())
        .await;
    check("L70", &adopted.is_ok());
}

#[tokio::test]
async fn associations__required__test_required_belongs_to_associations_have_a_correct_error_message(
) {
    let cx = Cx::isolated(&[]).await;
    tables(&cx).await;
    let errors = match ReqMustChild::new().create().on(cx.db()).await {
        Err(loco_orm::Error::Validation(errors)) => errors,
        other => panic!("expected a validation error, got {other:?}"),
    };
    check("L116", &errors.full_messages());
}
