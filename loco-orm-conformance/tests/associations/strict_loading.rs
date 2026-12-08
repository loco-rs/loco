//! `strict_loading_test.rb` (unit L1, D130).
//!
//! Rails' strict loading turns a *lazy* association read into `StrictLoadingViolationError`.
//! loco-orm has no lazy association reads: an association is read through the accessor of a
//! record loaded with `with(..)`, which exists only for the relations asked for, so a read
//! of an unloaded association does not compile (the `compile-fail` rows). What is left to
//! port is the other half of each test: *eagerly loaded* associations read fine, whatever
//! "strict by default" says. Rows about the per-record `strict_loading?` flag, the global
//! mode and the violation logger are na(R01), D130.
#![allow(clippy::too_many_lines)]

use loco_orm_conformance::ar::assoc::l1::{AuditLog, Mentor, Ship, StrictDeveloper};
use loco_orm_conformance::oracle::Dialect as OracleDialect;
use loco_orm_conformance::prelude::*;

/// `fixtures :developers, :developers_projects, :projects, :ships` (`strict_loading_test.rb:19`).
const FIXTURES: &[&str] = &["developers", "developers_projects", "projects", "ships"];

async fn first_developer(tx: &Transaction<'_>) -> StrictDeveloper {
    StrictDeveloper::query()
        .order_by(StrictDeveloper::id)
        .first(tx)
        .await
        .unwrap()
        .unwrap()
}

async fn mentored(tx: &Transaction<'_>) {
    let mentor = Mentor::new().name("Mentor").create(tx).await.unwrap();
    let dev = first_developer(tx).await;
    dev.change()
        .mentor_id(Some(mentor.id))
        .update(tx)
        .await
        .unwrap();
}

#[tokio::test]
async fn strict_loading__test_does_not_raise_on_eager_loading_a_strict_loading_belongs_to_relation()
{
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    mentored(&tx).await;
    let developer = StrictDeveloper::query()
        .with(StrictDeveloper::mentor)
        .order_by(StrictDeveloper::id)
        .first(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L505", &developer.mentor().cloned());
}

#[tokio::test]
async fn strict_loading__test_does_not_raise_on_eager_loading_a_belongs_to_relation_if_strict_loading_by_default(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    mentored(&tx).await;
    let developer = StrictDeveloper::query()
        .with(StrictDeveloper::mentor)
        .order_by(StrictDeveloper::id)
        .first(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L515", &developer.mentor().cloned());
}

async fn shipped(tx: &Transaction<'_>) {
    let dev = first_developer(tx).await;
    let ship = Ship::query()
        .order_by(Ship::id)
        .first(tx)
        .await
        .unwrap()
        .unwrap();
    ship.change()
        .developer_id(Some(dev.id))
        .update(tx)
        .await
        .unwrap();
}

#[tokio::test]
async fn strict_loading__test_does_not_raise_on_eager_loading_a_strict_loading_has_one_relation() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    shipped(&tx).await;
    let developer = StrictDeveloper::query()
        .with(StrictDeveloper::ship)
        .order_by(StrictDeveloper::id)
        .first(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L547", &developer.ship().cloned());
}

#[tokio::test]
async fn strict_loading__test_does_not_raise_on_eager_loading_a_has_one_relation_if_strict_loading_by_default(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    shipped(&tx).await;
    let developer = StrictDeveloper::query()
        .with(StrictDeveloper::ship)
        .order_by(StrictDeveloper::id)
        .first(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L555", &developer.ship().cloned());
}

async fn logged(tx: &Transaction<'_>) {
    let dev = first_developer(tx).await;
    for _ in 0..3 {
        AuditLog::new()
            .message("I am message")
            .developer_id(dev.id)
            .create(tx)
            .await
            .unwrap();
    }
}

#[tokio::test]
async fn strict_loading__test_does_not_raise_on_eager_loading_a_strict_loading_has_many_relation() {
    // The recorded `AuditLog` carries the id PostgreSQL's sequence handed out in the Rails run.
    if known_gap(OracleDialect::Postgres, "created-record-sequence-id") {
        return;
    }
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    logged(&tx).await;
    let developer = StrictDeveloper::query()
        .with(StrictDeveloper::audit_logs.order_by(AuditLog::id))
        .order_by(StrictDeveloper::id)
        .first(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L600", &developer.audit_logs().first().cloned());
}

#[tokio::test]
async fn strict_loading__test_does_not_raise_on_eager_loading_a_has_many_relation_if_strict_loading_by_default(
) {
    // The recorded `AuditLog` carries the id PostgreSQL's sequence handed out in the Rails run.
    if known_gap(OracleDialect::Postgres, "created-record-sequence-id") {
        return;
    }
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    logged(&tx).await;
    let developer = StrictDeveloper::query()
        .with(StrictDeveloper::audit_logs.order_by(AuditLog::id))
        .order_by(StrictDeveloper::id)
        .first(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L615", &developer.audit_logs().first().cloned());
}

use loco_orm_conformance::ar::assoc::l1::Project;

/// `Developer.first.projects << Project.first`.
async fn joined(tx: &Transaction<'_>) {
    let dev = first_developer(tx).await;
    let project = Project::query()
        .order_by(Project::id)
        .first(tx)
        .await
        .unwrap()
        .unwrap();
    dev.assoc(StrictDeveloper::projects)
        .push(&project, tx)
        .await
        .unwrap();
}

async fn with_projects(tx: &Transaction<'_>) -> Option<Project> {
    let developer = StrictDeveloper::query()
        .with(StrictDeveloper::projects)
        .order_by(StrictDeveloper::id)
        .first(tx)
        .await
        .unwrap()
        .unwrap();
    developer.projects().first().cloned()
}

#[tokio::test]
async fn strict_loading__test_does_not_raise_on_eager_loading_a_strict_loading_habtm_relation() {
    // Rails hands back an eager-loaded habtm in join-table row order (project 2 first); a
    // preload in loco-orm is in key order.
    if known_gap(OracleDialect::Sqlite, "oracle-fixture-physical-order")
        || known_gap(OracleDialect::Postgres, "oracle-fixture-physical-order")
    {
        return;
    }
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    joined(&tx).await;
    check("L647", &with_projects(&tx).await);
}

#[tokio::test]
async fn strict_loading__test_does_not_raise_on_eager_loading_a_habtm_relation_if_strict_loading_by_default(
) {
    // Rails hands back an eager-loaded habtm in join-table row order (project 2 first); a
    // preload in loco-orm is in key order.
    if known_gap(OracleDialect::Sqlite, "oracle-fixture-physical-order")
        || known_gap(OracleDialect::Postgres, "oracle-fixture-physical-order")
    {
        return;
    }
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    joined(&tx).await;
    check("L655", &with_projects(&tx).await);
}

#[tokio::test]
async fn strict_loading__test_does_not_raise_when_checking_if_new_record_included_in_eager_loaded_habtm_relation(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    joined(&tx).await;
    let developer = StrictDeveloper::query()
        .with(StrictDeveloper::projects)
        .order_by(StrictDeveloper::id)
        .first(&tx)
        .await
        .unwrap()
        .unwrap();
    // `Project.new` has no key: no loaded row is it.
    check(
        "L664",
        &developer.projects().iter().any(|p| *p.id.get() == 0),
    );
}
