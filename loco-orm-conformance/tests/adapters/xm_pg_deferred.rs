//! `adapters/postgresql/deferred_constraints_test.rb` (D3207): `set_constraints` on the Rails
//! schema's own `authors` and `lessons_students` foreign keys.
use loco_orm::constraints::{set_constraints, ConstraintMode};
use loco_orm::Error;
use loco_orm_conformance::models::Author;
use loco_orm_conformance::oracle::rails_skipped;
use loco_orm_conformance::prelude::*;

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
    let r: loco_orm::Result<()> = cx
        .db()
        .transaction(async |tx| {
            set_constraints(tx, ConstraintMode::Deferred, &[]).await?;
            create_author(tx).await?;
            set_constraints(tx, ConstraintMode::Immediate, &[]).await?;
            Ok(())
        })
        .await;
    check_err("L14", &r);
}

#[tokio::test]
async fn adapters__postgresql__deferred_constraints__test_defer_constraints_with_specific_fk() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    let (fk, _) = fk_names(cx.db()).await;
    let r: loco_orm::Result<()> = cx
        .db()
        .transaction(async |tx| {
            set_constraints(tx, ConstraintMode::Deferred, &[fk.as_str()]).await?;
            create_author(tx).await?;
            set_constraints(tx, ConstraintMode::Immediate, &[fk.as_str()]).await?;
            Ok(())
        })
        .await;
    check_err("L24", &r);
}

#[tokio::test]
async fn adapters__postgresql__deferred_constraints__test_defer_constraints_with_multiple_fks() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    let (fk, other) = fk_names(cx.db()).await;
    let names = [other.as_str(), fk.as_str()];
    let r: loco_orm::Result<()> = cx
        .db()
        .transaction(async |tx| {
            set_constraints(tx, ConstraintMode::Deferred, &names).await?;
            create_author(tx).await?;
            set_constraints(tx, ConstraintMode::Immediate, &names).await?;
            Ok(())
        })
        .await;
    check_err("L34", &r);
}

#[tokio::test]
async fn adapters__postgresql__deferred_constraints__test_defer_constraints_only_defers_single_fk()
{
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    let (_, other) = fk_names(cx.db()).await;
    let r: loco_orm::Result<()> = cx
        .db()
        .transaction(async |tx| {
            set_constraints(tx, ConstraintMode::Deferred, &[other.as_str()]).await?;
            create_author(tx).await
        })
        .await;
    check_err("L45", &r);
}
