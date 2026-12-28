//! `adapters/postgresql/deferred_constraints_test.rb` (D3207): `set_constraints` on the Rails
//! schema's own `authors` and `lessons_students` foreign keys.
use loco_orm::constraints::{set_constraints, ConstraintMode};
use loco_orm::Error;
use loco_orm_conformance::models::Author;
use loco_orm_conformance::oracle::{check_held, rails_skipped};
use loco_orm_conformance::prelude::*;

/// `assert_raises(InvalidForeignKey) { transaction { set_constraints(:deferred, ..);
/// assert_nothing_raised { create }; set_constraints(:immediate, ..) } }`: the deferred `create`
/// must succeed, and it is `SET CONSTRAINTS .. IMMEDIATE` that reports the violation.
async fn deferred_then_immediate(key: &str, db: &loco_orm::Db, names: &[&str]) {
    let mut created = None;
    let mut immediate_failed = false;
    let r: loco_orm::Result<()> = db
        .transaction(async |tx| {
            set_constraints(tx, ConstraintMode::Deferred, names).await?;
            created = Some(create_author(tx).await);
            let immediate = set_constraints(tx, ConstraintMode::Immediate, names).await;
            immediate_failed = immediate.is_err();
            immediate
        })
        .await;
    let created = created.expect("SET CONSTRAINTS .. DEFERRED runs");
    // The deferred create passes; the switch back is what raises.
    check_held(key, &["assert_raises"], created.is_ok() && immediate_failed);
    check_err(key, &r);
}

/// `@fk` and `@other_fk`: the names of the first foreign key of each table.
async fn fk_names(db: &loco_orm::Db) -> (String, String) {
    let fk = db.schema().foreign_keys("authors").await.unwrap();
    let other = db.schema().foreign_keys("lessons_students").await.unwrap();
    (
        fk.into_iter().next().unwrap().name.unwrap(),
        other.into_iter().next().unwrap().name.unwrap(),
    )
}

async fn create_author(tx: &loco_orm::Transaction<'_>) -> loco_orm::Result<()> {
    Author::new()
        .set(Author::author_address_id, -1)
        .set(Author::name, "John Doe")
        .create()
        .on(tx)
        .await
        .map(|_| ())
}

#[tokio::test]
async fn adapters__postgresql__deferred_constraints__test_defer_constraints() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    deferred_then_immediate("L14#0", cx.db(), &[]).await;
}

#[tokio::test]
async fn adapters__postgresql__deferred_constraints__test_defer_constraints_with_specific_fk() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    let (fk, _) = fk_names(cx.db()).await;
    deferred_then_immediate("L24#0", cx.db(), &[fk.as_str()]).await;
}

#[tokio::test]
async fn adapters__postgresql__deferred_constraints__test_defer_constraints_with_multiple_fks() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    let (fk, other) = fk_names(cx.db()).await;
    let names = [other.as_str(), fk.as_str()];
    deferred_then_immediate("L34#0", cx.db(), &names).await;
}

#[tokio::test]
async fn adapters__postgresql__deferred_constraints__test_defer_constraints_only_defers_single_fk()
{
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    let (_, other) = fk_names(cx.db()).await;
    // The create itself raises, before any commit: the key of `authors` was not deferred.
    let mut created = Ok(());
    let _: loco_orm::Result<()> = cx
        .db()
        .transaction(async |tx| {
            set_constraints(tx, ConstraintMode::Deferred, &[other.as_str()]).await?;
            created = create_author(tx).await;
            created.clone()
        })
        .await;
    check_err("L45", &created);
}
