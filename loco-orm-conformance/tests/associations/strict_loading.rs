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
use loco_orm_conformance::ar::assoc::q3::Relation;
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

/// `Ship.create!(developer: Developer.first, ..)`, then `Developer.preload(:ship).first`
/// (`strict_loading_test.rb:263`). `reload` is a second query; the ship is read through the
/// accessor of the reloaded record.
#[tokio::test]
async fn strict_loading__test_strict_loading_has_one_reload() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let dev = first_developer(&tx).await;
    let ship = Ship::new()
        .name("The Great Ship")
        .developer_id(Some(dev.id))
        .create(&tx)
        .await
        .unwrap();
    let developer = StrictDeveloper::query()
        .with(StrictDeveloper::ship)
        .order_by(StrictDeveloper::id)
        .first(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L269", &developer.ship().cloned());
    let developer = StrictDeveloper::query()
        .with(StrictDeveloper::ship)
        .find(developer.id, &tx)
        .await
        .unwrap();
    check("L273", &(developer.ship().cloned() == Some(ship)));
}

/// `Developer.preload(:audit_logs).all`, read, `reload`, read again (`:276`).
#[tokio::test]
async fn strict_loading__test_strict_loading_with_has_many() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let load = || async {
        StrictDeveloper::query()
            .with(StrictDeveloper::audit_logs)
            .order_by(StrictDeveloper::id)
            .all(&tx)
            .await
            .unwrap()
    };
    let devs = load().await;
    check(
        "L283",
        &devs
            .iter()
            .map(|d| Relation("AuditLog", d.audit_logs().to_vec()))
            .collect::<Vec<_>>(),
    );
    let devs = load().await;
    check(
        "L289",
        &devs
            .iter()
            .map(|d| Relation("AuditLog", d.audit_logs().to_vec()))
            .collect::<Vec<_>>(),
    );
}

/// `Developer.preload(:audit_logs).first`, `audit_logs.to_a`, `reload`, again (`:295`).
#[tokio::test]
async fn strict_loading__test_strict_loading_with_has_many_singular_association_and_reload() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let dev = StrictDeveloper::query()
        .with(StrictDeveloper::audit_logs)
        .order_by(StrictDeveloper::id)
        .first(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L299", &dev.audit_logs().to_vec());
    let dev = StrictDeveloper::query()
        .with(StrictDeveloper::audit_logs)
        .find(dev.id, &tx)
        .await
        .unwrap();
    check("L305", &dev.audit_logs().to_vec());
}

/// `Developer.preload(:audit_logs).first`, then `audit_logs.pluck(:id)` (`:354`): a loaded
/// association is read from memory.
#[tokio::test]
async fn strict_loading__test_preload_audit_logs_are_strict_loading_with_pluck() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let dev = StrictDeveloper::query()
        .with(StrictDeveloper::audit_logs)
        .order_by(StrictDeveloper::id)
        .first(&tx)
        .await
        .unwrap()
        .unwrap();
    check(
        "L358",
        &dev.audit_logs().iter().map(|l| l.id).collect::<Vec<_>>(),
    );
}
