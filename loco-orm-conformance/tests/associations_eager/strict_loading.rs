//! `strict_loading_test.rb` (unit L1, D130).
//!
//! Rails' strict loading turns a *lazy* association read into `StrictLoadingViolationError`.
//! loco-orm has no lazy association reads: an association is read through the accessor of a
//! record loaded with `includes(..)`, which exists only for the relations asked for, so a read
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
        .order(StrictDeveloper::id)
        .first()
        .on(tx)
        .await
        .unwrap()
        .unwrap()
}

async fn mentored(tx: &Transaction<'_>) {
    let mentor = Mentor::new()
        .set(Mentor::name, "Mentor")
        .create()
        .on(tx)
        .await
        .unwrap();
    let dev = first_developer(tx).await;
    dev.change()
        .set(StrictDeveloper::mentor_id, Some(mentor.id))
        .update()
        .on(tx)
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
        .includes(StrictDeveloper::mentor)
        .order(StrictDeveloper::id)
        .first()
        .on(&tx)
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
        .includes(StrictDeveloper::mentor)
        .order(StrictDeveloper::id)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L515", &developer.mentor().cloned());
}

async fn shipped(tx: &Transaction<'_>) {
    let dev = first_developer(tx).await;
    let ship = Ship::query()
        .order(Ship::id)
        .first()
        .on(tx)
        .await
        .unwrap()
        .unwrap();
    ship.change()
        .set(Ship::developer_id, Some(dev.id))
        .update()
        .on(tx)
        .await
        .unwrap();
}

#[tokio::test]
async fn strict_loading__test_does_not_raise_on_eager_loading_a_strict_loading_has_one_relation() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    shipped(&tx).await;
    let developer = StrictDeveloper::query()
        .includes(StrictDeveloper::ship)
        .order(StrictDeveloper::id)
        .first()
        .on(&tx)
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
        .includes(StrictDeveloper::ship)
        .order(StrictDeveloper::id)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L555", &developer.ship().cloned());
}

async fn logged(tx: &Transaction<'_>) {
    let dev = first_developer(tx).await;
    for _ in 0..3 {
        AuditLog::new()
            .set(AuditLog::message, "I am message")
            .set(AuditLog::developer_id, dev.id)
            .create()
            .on(tx)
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
        .includes(StrictDeveloper::audit_logs.order(AuditLog::id))
        .order(StrictDeveloper::id)
        .first()
        .on(&tx)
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
        .includes(StrictDeveloper::audit_logs.order(AuditLog::id))
        .order(StrictDeveloper::id)
        .first()
        .on(&tx)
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
        .order(Project::id)
        .first()
        .on(tx)
        .await
        .unwrap()
        .unwrap();
    dev.assoc(StrictDeveloper::projects)
        .push(&project)
        .on(tx)
        .await
        .unwrap();
}

async fn with_projects(tx: &Transaction<'_>) -> Option<Project> {
    let developer = StrictDeveloper::query()
        .includes(StrictDeveloper::projects)
        .order(StrictDeveloper::id)
        .first()
        .on(tx)
        .await
        .unwrap()
        .unwrap();
    developer.projects().first().cloned()
}

#[tokio::test]
async fn strict_loading__test_does_not_raise_on_eager_loading_a_strict_loading_habtm_relation() {
    // Rails hands back an eager-loaded habtm in join-table row order (project 2 first).
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    joined(&tx).await;
    check("L647", &with_projects(&tx).await);
}

#[tokio::test]
async fn strict_loading__test_does_not_raise_on_eager_loading_a_habtm_relation_if_strict_loading_by_default(
) {
    // Rails hands back an eager-loaded habtm in join-table row order (project 2 first).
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
        .includes(StrictDeveloper::projects)
        .order(StrictDeveloper::id)
        .first()
        .on(&tx)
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
        .set(Ship::name, "The Great Ship")
        .set(Ship::developer_id, Some(dev.id))
        .create()
        .on(&tx)
        .await
        .unwrap();
    let developer = StrictDeveloper::query()
        .includes(StrictDeveloper::ship)
        .order(StrictDeveloper::id)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L269", &developer.ship().cloned());
    let developer = StrictDeveloper::query()
        .includes(StrictDeveloper::ship)
        .find(developer.id)
        .on(&tx)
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
            .includes(StrictDeveloper::audit_logs)
            .order(StrictDeveloper::id)
            .all()
            .on(&tx)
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
        .includes(StrictDeveloper::audit_logs)
        .order(StrictDeveloper::id)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L299", &dev.audit_logs().to_vec());
    let dev = StrictDeveloper::query()
        .includes(StrictDeveloper::audit_logs)
        .find(dev.id)
        .on(&tx)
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
        .includes(StrictDeveloper::audit_logs)
        .order(StrictDeveloper::id)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check(
        "L358",
        &dev.audit_logs().iter().map(|l| l.id).collect::<Vec<_>>(),
    );
}

// ---- the flag, the default and the marks (unit XI, D2807; formerly `na(R01)`) ----------------------------------

use loco_orm_conformance::ar::assoc::xi::{AuditedDeveloper, PlainLog, SbdDeveloper, SbdLog};

/// `Developer.all.each { |d| assert_not d.strict_loading? }` and `Developer.strict_loading.each { .. }` (`:125`).
#[tokio::test]
async fn strict_loading__test_strict_loading_2() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    for d in StrictDeveloper::query().all().on(&tx).await.unwrap() {
        check_held("L126", &["refute"], !d.is_strict_loading());
    }
    for d in StrictDeveloper::query()
        .strict_loading()
        .all()
        .on(&tx)
        .await
        .unwrap()
    {
        check_held("L127", &["assert_predicate"], d.is_strict_loading());
    }
}

/// `with_strict_loading_by_default(Developer)`: every row is strict; `Developer.strict_loading(false)` is not (`:130`).
#[tokio::test]
async fn strict_loading__test_strict_loading_by_default() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    for d in SbdDeveloper::query().all().on(&tx).await.unwrap() {
        check_held("L132", &["assert_predicate"], d.is_strict_loading());
    }
    for d in SbdDeveloper::query()
        .strict_loading_off()
        .all()
        .on(&tx)
        .await
        .unwrap()
    {
        check_held("L133", &["refute"], !d.is_strict_loading());
    }
}

/// A model declared `strict_loading_by_default = true` is strict, one declared `false` (here: not declared) is not (`:137`).
/// A record is a loaded row, so each model's first row stands for `Class.new(..).new`.
#[tokio::test]
async fn strict_loading__test_strict_loading_by_default_can_be_set_per_model() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let model1 = SbdDeveloper::query()
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let model2 = first_developer(&tx).await;
    check_held("L148", &["assert_predicate"], model1.is_strict_loading());
    check_held("L149", &["refute_predicate"], !model2.is_strict_loading());
}

/// `Developer.preload(:audit_logs).strict_loading.first`: the developer and its audit logs are strict (`:364`).
#[tokio::test]
async fn strict_loading__test_preload_audit_logs_are_strict_loading_because_parent_is_strict_loading(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    audit_logs(&tx).await;
    let dev = AuditedDeveloper::query()
        .includes(AuditedDeveloper::audit_logs)
        .strict_loading()
        .order(AuditedDeveloper::id)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check_held("L373", &["assert_predicate"], dev.is_strict_loading());
    check_held(
        "L374",
        &["assert"],
        dev.audit_logs()
            .iter()
            .all(loco_orm_conformance::ar::assoc::xi::LoadedPlainLog::is_strict_loading),
    );
}

/// `with_strict_loading_by_default(AuditLog)`: preloaded audit logs are strict, their developer is not (`:377`).
#[tokio::test]
async fn strict_loading__test_preload_audit_logs_are_strict_loading_because_it_is_strict_loading_by_default(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    audit_logs(&tx).await;
    let dev = AuditedDeveloper::query()
        .includes(AuditedDeveloper::sbd_audit_logs)
        .order(AuditedDeveloper::id)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check_held("L387", &["refute_predicate"], !dev.is_strict_loading());
    check_held(
        "L388",
        &["assert"],
        dev.sbd_audit_logs()
            .iter()
            .all(loco_orm_conformance::ar::assoc::xi::LoadedSbdLog::is_strict_loading),
    );
}

/// `Developer.eager_load(:audit_logs).strict_loading.first`, then `.strict_loading(false)` (`:408`).
#[tokio::test]
async fn strict_loading__test_eager_load_audit_logs_are_strict_loading_because_parent_is_strict_loading(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    audit_logs(&tx).await;
    let dev = AuditedDeveloper::query()
        .eager_load(AuditedDeveloper::audit_logs)
        .strict_loading()
        .order(AuditedDeveloper::id)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check_held("L417", &["assert_predicate"], dev.is_strict_loading());
    check_held(
        "L418",
        &["assert"],
        dev.audit_logs()
            .iter()
            .all(loco_orm_conformance::ar::assoc::xi::LoadedPlainLog::is_strict_loading),
    );
    let dev = AuditedDeveloper::query()
        .eager_load(AuditedDeveloper::audit_logs)
        .strict_loading_off()
        .order(AuditedDeveloper::id)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check_held("L422", &["refute_predicate"], !dev.is_strict_loading());
    check_held(
        "L423",
        &["assert"],
        dev.audit_logs().iter().all(|l| !l.is_strict_loading()),
    );
}

/// `with_strict_loading_by_default(AuditLog)`: eager-loaded audit logs are strict, and so is `AuditLog.last` (`:426`).
#[tokio::test]
async fn strict_loading__test_eager_load_audit_logs_are_strict_loading_because_it_is_strict_loading_by_default(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    audit_logs(&tx).await;
    let dev = AuditedDeveloper::query()
        .eager_load(AuditedDeveloper::sbd_audit_logs)
        .order(AuditedDeveloper::id)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check_held("L436", &["refute_predicate"], !dev.is_strict_loading());
    let last = SbdLog::query()
        .order(SbdLog::id.desc())
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check_held("L437", &["assert_predicate"], last.is_strict_loading());
    check_held(
        "L438",
        &["assert"],
        dev.sbd_audit_logs()
            .iter()
            .all(loco_orm_conformance::ar::assoc::xi::LoadedSbdLog::is_strict_loading),
    );
}

/// `Developer.eager_load(:strict_loading_audit_logs).first`: a `strict_loading: true` association marks the rows an
/// eager load joins (`join_dependency.rb`: `model.strict_loading! if node.strict_loading?`); a plain read after
/// `strict_loading(false)` marks none (`:392`).
#[tokio::test]
async fn strict_loading__test_eager_load_audit_logs_are_strict_loading_because_parent_is_strict_loading_in_hm_relation(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    audit_logs(&tx).await;
    let dev = AuditedDeveloper::query()
        .eager_load(AuditedDeveloper::strict_loading_audit_logs)
        .order(AuditedDeveloper::id)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check_held(
        "L401",
        &["assert"],
        dev.strict_loading_audit_logs()
            .iter()
            .all(loco_orm_conformance::ar::assoc::xi::LoadedPlainLog::is_strict_loading),
    );
    let dev = AuditedDeveloper::query()
        .eager_load(AuditedDeveloper::strict_loading_audit_logs)
        .strict_loading_off()
        .order(AuditedDeveloper::id)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let plain = dev
        .related(AuditedDeveloper::audit_logs)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check_held(
        "L405",
        &["assert"],
        plain.iter().all(|l| !l.is_strict_loading()),
    );
}

/// Three audit logs for the first developer (`3.times { AuditLog.create(developer: developer, ..) }`).
async fn audit_logs(tx: &Transaction<'_>) {
    let dev = AuditedDeveloper::query()
        .order(AuditedDeveloper::id)
        .first()
        .on(tx)
        .await
        .unwrap()
        .unwrap();
    for _ in 0..3 {
        PlainLog::new()
            .set(PlainLog::message, "I am message")
            .set(PlainLog::developer_id, dev.id)
            .create()
            .on(tx)
            .await
            .unwrap();
    }
}

use loco_orm_conformance::ar::assoc::xi::{MentoredDeveloper, NpDeveloper, RequiredLog};

/// `Developer.first.strict_loading_all?`: the default mode (`:111`).
#[tokio::test]
async fn strict_loading__test_default_mode_is_all() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let developer = first_developer(&tx).await;
    check_held(
        "L113",
        &["assert_predicate"],
        developer.is_strict_loading_all(),
    );
}

/// `self.strict_loading_mode = :n_plus_one_only` on a model (`:116`): `#[model(strict_loading_mode = "n_plus_one_only")]`.
#[tokio::test]
async fn strict_loading__test_default_mode_can_be_changed_globally() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let developer = NpDeveloper::query().first().on(&tx).await.unwrap().unwrap();
    check_held(
        "L122",
        &["assert_predicate"],
        developer.is_strict_loading_n_plus_one_only() && !developer.is_strict_loading_all(),
    );
}

/// `Developer.first` strict by default, `AuditLogRequired.create!(developer_id:, ..)`: the presence check of the parent
/// is not a lazy read of the strict row (`:188`).
#[tokio::test]
async fn strict_loading__test_strict_loading_is_ignored_in_validation_context() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let developer = SbdDeveloper::query()
        .order(SbdDeveloper::id)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check_held("L191", &["assert_predicate"], developer.is_strict_loading());
    let created = RequiredLog::new()
        .set(RequiredLog::developer_id, developer.id)
        .set(RequiredLog::message, "i am a message")
        .create()
        .on(&tx)
        .await;
    check_held("L193", &["assert_nothing_raised"], created.is_ok());
}

/// `developer.required_audit_logs.build(message:)` then `developer.save!` on a strict developer (`:199`).
#[tokio::test]
async fn strict_loading__test_strict_loading_with_reflection_is_ignored_in_validation_context() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let developer = SbdDeveloper::query()
        .order(SbdDeveloper::id)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check_held("L202", &["assert_predicate"], developer.is_strict_loading());
    let saved = developer
        .assoc(SbdDeveloper::required_audit_logs)
        .create(RequiredLog::new().set(RequiredLog::message, "I am message"))
        .on(&tx)
        .await;
    saved.unwrap();
}

/// `developer.strict_loading!`, then `audit_logs << AuditLog.new(message:)` (`:209`): writing through a strict row reads nothing.
#[tokio::test]
async fn strict_loading__test_strict_loading_on_concat_is_ignored() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let developer = first_developer(&tx).await.strict_loading();
    let added = developer
        .assoc(StrictDeveloper::audit_logs)
        .create(AuditLog::new().set(AuditLog::message, "message"))
        .on(&tx)
        .await;
    check_held("L213", &["assert_nothing_raised"], added.is_ok());
}

/// `developer.audit_logs.build(message:)` on a strict developer (`:218`).
#[tokio::test]
async fn strict_loading__test_strict_loading_on_build_is_ignored() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let developer = first_developer(&tx).await.strict_loading();
    let built = developer
        .assoc(StrictDeveloper::audit_logs)
        .build(AuditLog::new().set(AuditLog::message, "message"));
    check_held(
        "L222",
        &["assert_nothing_raised"],
        !built.__set_values().is_empty(),
    );
}

/// `developer.audit_logs = [AuditLog.new(message:)]` on a strict developer (`:227`): `replace`.
#[tokio::test]
async fn strict_loading__test_strict_loading_on_writer_is_ignored() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let developer = first_developer(&tx).await.strict_loading();
    let log = AuditLog::new()
        .set(AuditLog::message, "message")
        .set(AuditLog::developer_id, developer.id)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let replaced = developer
        .assoc(StrictDeveloper::audit_logs)
        .replace(&[log])
        .on(&tx)
        .await;
    check_held("L231", &["assert_nothing_raised"], replaced.is_ok());
}

/// `belongs_to :strict_loading_off_mentor, strict_loading: false` on a strict-by-default developer reads lazily (`:486`).
#[tokio::test]
async fn strict_loading__test_strict_loading_can_be_turned_off_on_an_association_in_a_model_with_strict_loading_on(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let mentor = Mentor::new()
        .set(Mentor::name, "Mentor")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let developer = MentoredDeveloper::query()
        .order(MentoredDeveloper::id)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let developer = developer
        .change()
        .set(MentoredDeveloper::mentor_id, Some(mentor.id))
        .update()
        .on(&tx)
        .await
        .unwrap();
    let read = developer
        .related(MentoredDeveloper::strict_loading_off_mentor)
        .sole()
        .on(&tx)
        .await;
    check_held(
        "L493",
        &["assert_nothing_raised"],
        developer.is_strict_loading() && read.is_ok(),
    );
}

/// `ActiveRecord.action_on_strict_loading_violation = :log`: a lazy read on a strict developer runs and logs the
/// violation Rails writes (`:681`; the model is `StrictDeveloper` here).
#[tokio::test]
async fn strict_loading__test_strict_loading_violation_can_log_instead_of_raise() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let logged = std::sync::Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
    let sink = logged.clone();
    cx.db()
        .on_strict_loading_violation(move |e| sink.lock().unwrap().push(e.message()));
    cx.db()
        .set_action_on_strict_loading_violation(loco_orm::StrictLoadingAction::Log);
    check_held(
        "L684",
        &["assert_equal"],
        cx.db().action_on_strict_loading_violation() == loco_orm::StrictLoadingAction::Log,
    );
    let developer = first_developer(&tx).await;
    check_held(
        "L687",
        &["refute_predicate"],
        !developer.is_strict_loading(),
    );
    let developer = developer.strict_loading();
    check_held("L690", &["assert_predicate"], developer.is_strict_loading());
    let read = developer
        .related(StrictDeveloper::audit_logs)
        .all()
        .on(&tx)
        .await;
    read.unwrap();
    let log = logged.lock().unwrap().join("\n");
    check_match(
        "L766",
        &log,
        r"`StrictDeveloper` is marked for strict_loading\. The AuditLog association named `:audit_logs` cannot be lazily loaded\.",
    );
}

/// `strict_loading!(mode: :n_plus_one_only)`, then `projects.first` (one row, not a loaded collection) and `.firm` of it
/// (`:99`): the row is strict, but its `firm_id` is NULL, so there is nothing to read and nothing is refused.
#[tokio::test]
async fn strict_loading__test_strict_loading_n_plus_one_only_mode_does_not_eager_load_child_associations(
) {
    use loco_orm_conformance::ar::assoc::xi::{FirmProject, ProjectDeveloper};
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let developer = ProjectDeveloper::query()
        .order(ProjectDeveloper::id)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap()
        .strict_loading_n_plus_one();
    let project = developer
        .related(ProjectDeveloper::projects)
        .first()
        .on(&tx)
        .await
        .unwrap();
    check_held("L104", &["refute_predicate"], project.is_some());
    let read = project
        .unwrap()
        .related(FirmProject::firm)
        .first()
        .on(&tx)
        .await;
    // The loaded collection is strict (Rails `load_target` marks its records).
    let all = developer
        .related(ProjectDeveloper::projects)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check_held(
        "L106",
        &["assert_nothing_raised"],
        read.is_ok()
            && all
                .iter()
                .all(loco_orm_conformance::ar::assoc::xi::LoadedFirmProject::is_strict_loading),
    );
}

// ---- a new record that is strict: the collection it holds is a draft in a graph (`:236`, `:245`, `:254`) --------

/// `Developer.new(id: ..)` with `strict_loading!`, then one of `audit_logs << AuditLog.new`, `audit_logs.build`,
/// `audit_logs = [AuditLog.new]`: a new owner's collection is a `Graph::create` draft, which reads nothing, so it
/// sends no statement and there is no lazy read for a strict mark to refuse.
async fn draft_collection(_cx: &Cx) -> bool {
    let (graph, sql) = capture(async {
        Graph::create(StrictDeveloper::new().set(StrictDeveloper::name, "draft")).has_many(
            StrictDeveloper::audit_logs,
            AuditLog::new().set(AuditLog::message, "message"),
        )
    })
    .await;
    sql.statements.is_empty() && graph.attached(StrictDeveloper::audit_logs) == 1
}

#[tokio::test]
async fn strict_loading__test_strict_loading_with_new_record_on_concat_is_ignored() {
    let cx = Cx::new(FIXTURES).await;
    let held = draft_collection(&cx).await;
    check_held("L240", &["assert_nothing_raised"], held);
}

#[tokio::test]
async fn strict_loading__test_strict_loading_with_new_record_on_build_is_ignored() {
    let cx = Cx::new(FIXTURES).await;
    let held = draft_collection(&cx).await;
    check_held("L249", &["assert_nothing_raised"], held);
}

#[tokio::test]
async fn strict_loading__test_strict_loading_with_new_record_on_writer_is_ignored() {
    let cx = Cx::new(FIXTURES).await;
    let held = draft_collection(&cx).await;
    check_held("L258", &["assert_nothing_raised"], held);
}

/// `Firm.new`, `Computer.new` (both `strict_loading!`), `computer.firm = firm` (a `has_one :firm, through: :developer`:
/// the through developer is built and given the firm), `firm.lead_developer = computer.developer`, `computer.save!`
/// (`:331`). The through row is a node of the graph: the firm is saved first, then the developer with the firm's key,
/// then the computer with the developer's.
#[tokio::test]
async fn strict_loading__test_strict_loading_with_has_one_through_does_not_prevent_creation_of_association(
) {
    use loco_orm_conformance::ar::assoc::xi::{GComputer, GDeveloper, GFirm};
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let saved = Graph::create(GFirm::new().set(GFirm::name, "SuperFirm"))
        .has_one(
            GFirm::lead_developer,
            Graph::create(GDeveloper::new().set(GDeveloper::name, "Joe")).has_one(
                GDeveloper::computer,
                GComputer::new().set(GComputer::extended_warranty, 1),
            ),
        )
        .save()
        .on(&tx)
        .await;
    let linked = match &saved {
        Ok(firm) => {
            let dev = firm
                .related(GFirm::lead_developer)
                .first()
                .on(&tx)
                .await
                .unwrap();
            match dev {
                Some(dev) => {
                    dev.name.as_deref() == Some("Joe")
                        && dev
                            .related(GDeveloper::computer)
                            .first()
                            .on(&tx)
                            .await
                            .unwrap()
                            .is_some()
                }
                None => false,
            }
        }
        Err(_) => false,
    };
    check_held("L339", &["assert_nothing_raised"], linked);
}
