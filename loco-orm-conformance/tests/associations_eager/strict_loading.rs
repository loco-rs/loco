//! `strict_loading_test.rb` (unit L1, D130).
//!
//! Rails' strict loading turns a *lazy* association read into `StrictLoadingViolationError`. The lazy
//! read of loco-orm is `record.related(..)`; on a strict row it is `Error::StrictLoading` (D4451, the
//! ports on the models of `ar::assoc::sl`). The accessor of a relation that was not loaded does not
//! compile at all. The ports on `ar::assoc::l1` are the other half of each test: *eagerly loaded*
//! associations read fine, whatever "strict by default" says.
#![allow(clippy::too_many_lines)]

use loco_orm::NewRow as _;
use loco_orm_conformance::ar::assoc::l1::{AuditLog, Mentor, Ship, StrictDeveloper};
use loco_orm_conformance::ar::assoc::q3::Relation;
use loco_orm_conformance::oracle::Dialect as OracleDialect;
use loco_orm_conformance::prelude::*;

/// `fixtures :developers, :developers_projects, :projects, :ships` (`strict_loading_test.rb:19`).
const FIXTURES: &[&str] = &["developers", "developers_projects", "projects", "ships"];

/// `Developer` with the associations marked `strict_loading: true`, and `Developer` inside
/// `with_strict_loading_by_default(Developer)`. A strict record reads a loaded association as any other does;
/// the checks take the value only from a strict record.
mod eager {
    use loco_orm_conformance::prelude::*;

    #[model(table_name = "mentors")]
    pub struct Mentor {
        pub id: Id<Mentor>,
        pub name: Option<String>,
    }
    loco_orm_conformance::ser_model!(Mentor);

    #[model(table_name = "ships")]
    pub struct Ship {
        pub id: Id<Ship>,
        pub name: Option<String>,
        pub developer_id: Option<i64>,
        #[column(default)]
        pub treasures_count: Option<i32>,
        pub pirate_id: Option<i32>,
        pub update_only_pirate_id: Option<i32>,
        #[timestamp(none)]
        pub created_at: Option<NaiveDateTime>,
        pub created_on: Option<NaiveDateTime>,
        #[timestamp(none)]
        pub updated_at: Option<NaiveDateTime>,
        pub updated_on: Option<NaiveDateTime>,
    }
    loco_orm_conformance::ser_model!(Ship);

    #[model(table_name = "audit_logs")]
    pub struct AuditLog {
        pub id: Id<AuditLog>,
        pub message: String,
        pub developer_id: i64,
        pub unvalidated_developer_id: Option<i32>,
    }
    loco_orm_conformance::ser_model!(AuditLog);

    #[model(table_name = "projects")]
    pub struct Project {
        pub id: Id<Project>,
        pub name: Option<String>,
        #[column(name = "type")]
        pub type_: Option<String>,
        pub firm_id: Option<i64>,
        pub mentor_id: Option<i32>,
    }
    loco_orm_conformance::ser_model!(Project);

    #[model(table_name = "developers")]
    #[belongs_to(strict_loading_mentor: Mentor, foreign_key = mentor_id, strict_loading)]
    #[has_one(strict_loading_ship: Ship, foreign_key = developer_id, strict_loading)]
    #[has_and_belongs_to_many(projects: Project, join_table = "developers_projects", foreign_key = "developer_id", association_foreign_key = "project_id")]
    #[has_many(strict_loading_opt_audit_logs: AuditLog, foreign_key = developer_id, strict_loading)]
    #[has_and_belongs_to_many(strict_loading_projects: Project, join_table = "developers_projects", foreign_key = "developer_id", association_foreign_key = "project_id", strict_loading)]
    pub struct Developer {
        pub id: Id<Developer>,
        pub name: Option<String>,
        pub mentor_id: Option<Id<Mentor>>,
    }

    #[model(table_name = "developers", strict_loading_by_default)]
    #[belongs_to(mentor: Mentor)]
    #[has_one(ship: Ship, foreign_key = developer_id)]
    #[has_many(audit_logs: AuditLog, foreign_key = developer_id)]
    #[has_and_belongs_to_many(projects: Project, join_table = "developers_projects", foreign_key = "developer_id", association_foreign_key = "project_id")]
    pub struct ByDefault {
        pub id: Id<ByDefault>,
        pub name: Option<String>,
        pub mentor_id: Option<Id<Mentor>>,
    }
}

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
        .update_columns()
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
    let developer = eager::Developer::query()
        .includes(eager::Developer::strict_loading_mentor)
        .order(eager::Developer::id)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L505", &developer.strict_loading_mentor().cloned());
}

#[tokio::test]
async fn strict_loading__test_does_not_raise_on_eager_loading_a_belongs_to_relation_if_strict_loading_by_default(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    mentored(&tx).await;
    let developer = eager::ByDefault::query()
        .includes(eager::ByDefault::mentor)
        .order(eager::ByDefault::id)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check(
        "L515",
        &developer
            .is_strict_loading()
            .then(|| developer.mentor().map(|m| eager::Mentor::clone(m))),
    );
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
        .update_columns()
        .on(tx)
        .await
        .unwrap();
}

#[tokio::test]
async fn strict_loading__test_does_not_raise_on_eager_loading_a_strict_loading_has_one_relation() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    shipped(&tx).await;
    let developer = eager::Developer::query()
        .includes(eager::Developer::strict_loading_ship)
        .order(eager::Developer::id)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L547", &developer.strict_loading_ship().cloned());
}

#[tokio::test]
async fn strict_loading__test_does_not_raise_on_eager_loading_a_has_one_relation_if_strict_loading_by_default(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    shipped(&tx).await;
    let developer = eager::ByDefault::query()
        .includes(eager::ByDefault::ship)
        .order(eager::ByDefault::id)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check(
        "L555",
        &developer
            .is_strict_loading()
            .then(|| developer.ship().map(|s| eager::Ship::clone(s))),
    );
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
    let developer = eager::Developer::query()
        .includes(eager::Developer::strict_loading_opt_audit_logs)
        .order(eager::Developer::id)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let first = developer
        .strict_loading_opt_audit_logs()
        .iter()
        .min_by_key(|log| log.id);
    check("L600", &first.cloned());
}

#[tokio::test]
async fn strict_loading__test_does_not_raise_on_eager_loading_a_has_many_relation_if_strict_loading_by_default(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    logged(&tx).await;
    let developer = eager::ByDefault::query()
        .includes(eager::ByDefault::audit_logs.order(eager::AuditLog::id))
        .order(eager::ByDefault::id)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check(
        "L615",
        &developer.is_strict_loading().then(|| {
            developer
                .audit_logs()
                .first()
                .map(|l| eager::AuditLog::clone(l))
        }),
    );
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

#[tokio::test]
async fn strict_loading__test_does_not_raise_on_eager_loading_a_strict_loading_habtm_relation() {
    // Rails hands back an eager-loaded habtm in join-table row order (project 2 first).
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    joined(&tx).await;
    let developer = eager::Developer::query()
        .includes(eager::Developer::strict_loading_projects)
        .order(eager::Developer::id)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check(
        "L647",
        &developer.strict_loading_projects().first().cloned(),
    );
}

#[tokio::test]
async fn strict_loading__test_does_not_raise_on_eager_loading_a_habtm_relation_if_strict_loading_by_default(
) {
    // Rails hands back an eager-loaded habtm in join-table row order (project 2 first).
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    joined(&tx).await;
    let developer = eager::ByDefault::query()
        .includes(eager::ByDefault::projects)
        .order(eager::ByDefault::id)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check(
        "L655",
        &developer.is_strict_loading().then(|| {
            developer
                .projects()
                .first()
                .map(|p| eager::Project::clone(p))
        }),
    );
}

#[tokio::test]
async fn strict_loading__test_does_not_raise_when_checking_if_new_record_included_in_eager_loaded_habtm_relation(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    joined(&tx).await;
    let developer = eager::Developer::query()
        .includes(eager::Developer::projects)
        .strict_loading()
        .order(eager::Developer::id)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    // `include?(Project.new)`: `==` of the new record with each loaded one, and nothing is read for it.
    let new = eager::Project::new().unsaved(&tx).await.unwrap();
    let (included, sql) = capture(async { developer.projects().iter().any(|p| new == **p) }).await;
    check(
        "L664",
        &(developer.is_strict_loading() && sql.statements.is_empty()).then_some(included),
    );
}

/// `Developer.preload(:ship).first` and `reload` (`:263`). Rails preloads again what a strict record had loaded;
/// here the reloaded record has nothing loaded, and strict, so the ship cannot be read (guide section 556).
#[tokio::test]
async fn strict_loading__test_strict_loading_has_one_reload() {
    if known_gap(OracleDialect::Sqlite, "reload-forgets-preloads")
        || known_gap(OracleDialect::Postgres, "reload-forgets-preloads")
    {
        return;
    }
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let dev = first_developer(&tx).await;
    let ship = eager::Ship::new()
        .set(eager::Ship::name, "The Great Ship")
        .set(eager::Ship::developer_id, Some(*dev.id.get()))
        .create()
        .on(&tx)
        .await
        .unwrap();
    let developer = eager::ByDefault::query()
        .includes(eager::ByDefault::ship)
        .order(eager::ByDefault::id)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L268", &developer.is_strict_loading());
    check("L269", &developer.ship().map(|s| eager::Ship::clone(s)));
    let developer = developer.reload().on(&tx).await.unwrap();
    let reloaded = developer.related(eager::ByDefault::ship).first();
    let reloaded = reloaded.on(&tx).await.unwrap();
    check("L273/0:assert_equal", &reloaded);
    check("L273", &(reloaded == Some(ship)));
}

/// The rows of loaded audit logs, each as strict as its developer.
fn logs(
    loaded: &[eager::LoadedAuditLog<(loco_orm::load::StrictMark, ())>],
) -> Vec<eager::AuditLog> {
    loaded.iter().map(|l| eager::AuditLog::clone(l)).collect()
}

/// `Developer.preload(:audit_logs).all`, read, `reload`, read again (`:276`).
#[tokio::test]
async fn strict_loading__test_strict_loading_with_has_many() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let load = || async {
        eager::ByDefault::query()
            .includes(eager::ByDefault::audit_logs)
            .order(eager::ByDefault::id)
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
            .all(eager::LoadedByDefault::is_strict_loading)
            .then(|| {
                devs.iter()
                    .map(|d| Relation("AuditLog", logs(d.audit_logs())))
                    .collect::<Vec<_>>()
            }),
    );
    let devs = load().await;
    check(
        "L289",
        &devs
            .iter()
            .map(|d| Relation("AuditLog", logs(d.audit_logs())))
            .collect::<Vec<_>>(),
    );
}

/// `Developer.preload(:audit_logs).first`, `audit_logs.to_a`, `reload`, again (`:295`): as the `has_one` above.
#[tokio::test]
async fn strict_loading__test_strict_loading_with_has_many_singular_association_and_reload() {
    if known_gap(OracleDialect::Sqlite, "reload-forgets-preloads")
        || known_gap(OracleDialect::Postgres, "reload-forgets-preloads")
    {
        return;
    }
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let dev = eager::ByDefault::query()
        .includes(eager::ByDefault::audit_logs)
        .order(eager::ByDefault::id)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check(
        "L299",
        &dev.is_strict_loading().then(|| logs(dev.audit_logs())),
    );
    let dev = dev.reload().on(&tx).await.unwrap();
    let again = dev.related(eager::ByDefault::audit_logs).all().on(&tx);
    check("L305", &again.await.unwrap().len());
}

/// `Developer.preload(:audit_logs).first`, then `audit_logs.pluck(:id)` (`:354`): a loaded
/// association is read from memory.
#[tokio::test]
async fn strict_loading__test_preload_audit_logs_are_strict_loading_with_pluck() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let dev = eager::ByDefault::query()
        .includes(eager::ByDefault::audit_logs)
        .order(eager::ByDefault::id)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    // The preloaded association is a slice: `pluck` on it is a `map`, and reads no row.
    check(
        "L358",
        &dev.is_strict_loading()
            .then(|| dev.audit_logs().iter().map(|l| l.id).collect::<Vec<_>>()),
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

/// `Class.new { self.strict_loading_by_default = true }.new` is strict, one that says `false` is not (`:137`).
#[tokio::test]
async fn strict_loading__test_strict_loading_by_default_can_be_set_per_model() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let model1 = sl::StrictByDefault::new().unsaved(&tx).await.unwrap();
    let model2 = sl::OptsOut::new().unsaved(&tx).await.unwrap();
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

/// `Developer.eager_load(:strict_loading_audit_logs).first` (`:392`). Rails marks the rows through the association's
/// scope, `-> { strict_loading }`; a scope here has no such mark, and the association's own option `strict_loading`
/// says it. A plain read after `strict_loading(false)` marks none.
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

/// `Class.new { self.strict_loading_mode = :n_plus_one_only }.new` (`:116`): the mode alone, on a new record.
#[tokio::test]
async fn strict_loading__test_default_mode_can_be_changed_globally() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let developer = sl::ModeOnly::new().unsaved(&tx).await.unwrap();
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
    let log = RequiredLog::new().set(RequiredLog::message, "I am message");
    let saved = Graph::update(developer.change())
        .has_many(SbdDeveloper::required_audit_logs, log)
        .save()
        .on(&tx)
        .await;
    saved.unwrap();
    let written = RequiredLog::filter(RequiredLog::developer_id.eq(developer.id));
    if written.count().on(&tx).await.unwrap() != 1 {
        panic!("the save did not write the log");
    }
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

/// `developer.audit_logs = [AuditLog.new(message:)]` on a strict developer (`:227`).
#[tokio::test]
async fn strict_loading__test_strict_loading_on_writer_is_ignored() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let developer = first_developer(&tx).await.strict_loading();
    let replaced = developer
        .assoc(StrictDeveloper::audit_logs)
        .replace_with(&[], [AuditLog::new().set(AuditLog::message, "message")])
        .on(&tx)
        .await;
    let written = replaced.is_ok_and(|logs| logs.len() == 1 && logs[0].message == "message");
    check_held("L231", &["assert_nothing_raised"], written);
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
    let (project, sql) = capture(
        developer
            .related(ProjectDeveloper::projects)
            .first()
            .on(&tx),
    )
    .await;
    let project = project.unwrap();
    // `first` read one row and left the collection as it was: not loaded.
    let projects = developer.assoc(ProjectDeveloper::projects).collection();
    check_held(
        "L104",
        &["refute_predicate"],
        !projects.loaded()
            && project.is_some()
            && sql.statements.len() == 1
            && sql.statements[0].contains("LIMIT"),
    );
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

/// `Developer.new(id: Developer.first.id)`, strict: a draft of a model that is strict by default, with the key of a
/// stored row (whose own logs cannot be read lazily). An unsaved record takes its children in a `Graph`.
async fn strict_draft(tx: &Transaction<'_>) -> Graph<SbdDeveloper> {
    let first = SbdDeveloper::query()
        .order(SbdDeveloper::id)
        .first()
        .on(tx)
        .await
        .unwrap()
        .unwrap();
    let lazy = first
        .related(SbdDeveloper::required_audit_logs)
        .all()
        .on(tx)
        .await;
    if !matches!(lazy, Err(loco_orm::Error::StrictLoading { .. })) {
        panic!("the model is not strict: {lazy:?}");
    }
    Graph::create(SbdDeveloper::new().set(SbdDeveloper::id, first.id))
}

/// `developer.audit_logs << AuditLog.new(message: "message")`: the record as a node of its own.
#[tokio::test]
async fn strict_loading__test_strict_loading_with_new_record_on_concat_is_ignored() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let draft = strict_draft(&tx).await;
    let (graph, sql) = capture(async {
        draft.has_many(
            SbdDeveloper::required_audit_logs,
            Graph::create(RequiredLog::new().set(RequiredLog::message, "message")),
        )
    })
    .await;
    check_held(
        "L240",
        &["assert_nothing_raised"],
        sql.statements.is_empty() && graph.attached(SbdDeveloper::required_audit_logs) == 1,
    );
}

/// `developer.audit_logs.build(message: "message")`: the values of a new child.
#[tokio::test]
async fn strict_loading__test_strict_loading_with_new_record_on_build_is_ignored() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let draft = strict_draft(&tx).await;
    let (graph, sql) = capture(async {
        draft.has_many(
            SbdDeveloper::required_audit_logs,
            RequiredLog::new().set(RequiredLog::message, "message"),
        )
    })
    .await;
    check_held(
        "L249",
        &["assert_nothing_raised"],
        sql.statements.is_empty() && graph.attached(SbdDeveloper::required_audit_logs) == 1,
    );
}

/// `developer.audit_logs = [AuditLog.new(message: "message")]`: a draft has no children to replace, so the list
/// is what it is given.
#[tokio::test]
async fn strict_loading__test_strict_loading_with_new_record_on_writer_is_ignored() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let draft = strict_draft(&tx).await;
    let logs =
        RequiredLog::query().build_many([RequiredLog::new().set(RequiredLog::message, "message")]);
    let (graph, sql) = capture(async {
        let [log] = <[_; 1]>::try_from(logs).ok().unwrap();
        draft.has_many(SbdDeveloper::required_audit_logs, log)
    })
    .await;
    check_held(
        "L258",
        &["assert_nothing_raised"],
        sql.statements.is_empty() && graph.attached(SbdDeveloper::required_audit_logs) == 1,
    );
}

/// `computer.firm = firm` (a `has_one :firm, through: :developer`), `computer.developer.name = "Joe"`, `computer.save!`
/// (`:331`). Both models are strict by default, for `strict_loading!` on each new object. `firm.lead_developer =
/// computer.developer`, the same developer reached from its firm a second time, has no form in a graph.
#[tokio::test]
async fn strict_loading__test_strict_loading_with_has_one_through_does_not_prevent_creation_of_association(
) {
    use loco_orm_conformance::ar::assoc::xi::{GComputer, GDeveloper, GFirm};
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let saved = Graph::create(GComputer::new().set(GComputer::extended_warranty, 1))
        .belongs_to(
            GComputer::owned_by,
            Graph::create(GDeveloper::new().set(GDeveloper::name, "Joe")),
        )
        .through_parent(
            GComputer::firm,
            Graph::create(GFirm::new().set(GFirm::name, "SuperFirm")),
        )
        .save()
        .on(&tx)
        .await;
    let linked = match &saved {
        Ok(computer) => {
            // The saved computer is strict, and that did not stop the save.
            let lazy = computer.related(GComputer::firm).first().on(&tx).await;
            let dev = GDeveloper::find(computer.developer).on(&tx).await.unwrap();
            let firm = dev.related(GDeveloper::firm).first().on(&tx).await.unwrap();
            matches!(lazy, Err(loco_orm::Error::StrictLoading { .. }))
                && dev.name.as_deref() == Some("Joe")
                && firm.is_some_and(|f| f.name.as_deref() == Some("SuperFirm"))
        }
        Err(_) => false,
    };
    check_held("L339", &["assert_nothing_raised"], linked);
}

// ---- lazy reads on a strict record ---------------------------------------------------------------------------------

use loco_orm_conformance::ar::assoc::sl;
use loco_orm_conformance::oracle::{unchecked, Dialect};

/// The class, the message Rails builds for it, and the error itself: `(owner, association, target)`.
fn violation<T: std::fmt::Debug>(key: &str, read: Result<T, Error>, message: &str) {
    let ours = read.as_ref().unwrap_err().to_string();
    if ours != message {
        panic!("{key}: `{ours}` is not `{message}`");
    }
    check_err(key, &read);
}

/// The association is strict, not its owner.
fn plain(dev: &sl::Developer) {
    if dev.is_strict_loading() {
        panic!("the developer itself is strict");
    }
}

fn refused(owner: &str, target: &str, association: &str) -> String {
    format!("`{owner}` is marked for strict_loading. The {target} association named `:{association}` cannot be lazily loaded. \
         Load it with the records: add `.preload({owner}::{association})` to the query.")
}

async fn developer(tx: &Transaction<'_>) -> sl::Developer {
    let found = sl::Developer::query().order(sl::Developer::id).first();
    found.on(tx).await.unwrap().unwrap()
}

async fn by_default(
    tx: &Transaction<'_>,
) -> sl::LoadedStrictByDefault<(loco_orm::load::StrictMark, ())> {
    let found = sl::StrictByDefault::query()
        .order(sl::StrictByDefault::id)
        .first();
    found.on(tx).await.unwrap().unwrap()
}

/// `mentor = Mentor.create!(name: "Mentor"); developer.update_column(:mentor_id, mentor.id)`.
async fn give_mentor(tx: &Transaction<'_>) {
    let mentor = sl::Mentor::new().set(sl::Mentor::name, "Mentor");
    let mentor = mentor.create().on(tx).await.unwrap();
    let id = developer(tx).await.id;
    let update = sl::Developer::filter(sl::Developer::id.eq(id)).change();
    let update = update.set(sl::Developer::mentor_id, Some(mentor.id));
    if update.update_all().on(tx).await.unwrap() != 1 {
        panic!("the developer was not updated");
    }
}

/// `Ship.first.update_column(:developer_id, developer.id)`.
async fn give_ship(tx: &Transaction<'_>) -> sl::Ship {
    let ship = sl::Ship::query().order(sl::Ship::id).first();
    let ship = ship.on(tx).await.unwrap().unwrap();
    let id = developer(tx).await.id.into_inner();
    let update = sl::Ship::filter(sl::Ship::id.eq(ship.id)).change();
    let update = update.set(sl::Ship::developer_id, Some(id)).update_all();
    if update.on(tx).await.unwrap() != 1 {
        panic!("the ship was not updated");
    }
    ship
}

/// Three audit logs of the first developer.
async fn give_logs(tx: &Transaction<'_>) {
    let id = developer(tx).await.id.into_inner();
    for _ in 0..3 {
        let log = sl::AuditLog::new()
            .set(sl::AuditLog::developer_id, id)
            .set(sl::AuditLog::message, "I am message");
        log.create().on(tx).await.unwrap();
    }
}

/// `developer.projects << Project.first`.
async fn give_project(tx: &Transaction<'_>) {
    let project = sl::Project::query().order(sl::Project::id).first();
    let project = project.on(tx).await.unwrap().unwrap();
    let developer = developer(tx).await;
    let projects = developer.assoc(sl::Developer::projects);
    projects.push(&project).on(tx).await.unwrap();
}

/// `strict_loading!`, `strict_loading!(false)` and `strict_loading!(mode: :n_plus_one_only)` (`:20`).
#[tokio::test]
async fn strict_loading__test_strict_loading() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let dev = developer(&tx).await;
    check_held("L22", &["refute_predicate"], !dev.is_strict_loading());
    let dev = dev.strict_loading();
    check("L24", &dev.is_strict_loading());
    check_held("L25", &["assert_predicate"], dev.is_strict_loading());
    let read = dev.related(sl::Developer::audit_logs).all().on(&tx).await;
    violation("L27", read, &refused("Developer", "AuditLog", "audit_logs"));
    let dev = dev.strict_loading_off();
    check("L31", &dev.is_strict_loading());
    check_held("L32", &["refute_predicate"], !dev.is_strict_loading());
    let read = dev.related(sl::Developer::audit_logs).all().on(&tx).await;
    check_held("L34", &["assert_nothing_raised"], read.is_ok());
    let dev = dev.strict_loading_n_plus_one();
    check("L38", &dev.is_strict_loading());
    let only = dev.is_strict_loading_n_plus_one_only();
    check_held("L39", &["assert_predicate"], only);
}

/// `n_plus_one_only`: a `has_many` loads, its rows are strict (`:42`).
#[tokio::test]
async fn strict_loading__test_strict_loading_n_plus_one_only_mode_with_has_many() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = sl::Firm::new().set(sl::Firm::name, "NASA");
    let firm = firm.create().on(&tx).await.unwrap();
    let project = sl::Project::new()
        .set(sl::Project::name, "Apollo")
        .set(sl::Project::firm_id, Some(firm.id));
    let project = project.create().on(&tx).await.unwrap();
    let dev = developer(&tx).await;
    let projects = dev.assoc(sl::Developer::projects);
    projects.push(&project).on(&tx).await.unwrap();

    let dev = developer(&tx).await.strict_loading_n_plus_one();
    check_held("L51", &["assert_predicate"], dev.is_strict_loading());
    let message = refused("Project", "Firm", "firm");

    let read = dev.related(sl::Developer::projects).all().on(&tx).await;
    check_held("L54", &["assert_nothing_raised"], read.is_ok());
    let read = read.unwrap();
    let strict = !read.is_empty() && read.iter().all(|p| p.is_strict_loading());
    check("L59", &strict);
    let apollo = read.iter().find(|p| p.id == project.id).unwrap();
    let read = apollo.related(sl::Project::firm).sole().on(&tx).await;
    violation("L60", read, &message);

    let extended = dev.related(sl::Developer::projects_extended_by_name);
    let read = extended.all().on(&tx).await;
    check_held("L64", &["assert_nothing_raised"], read.is_ok());
    let read = read.unwrap();
    let strict = !read.is_empty() && read.iter().all(|p| p.is_strict_loading());
    check("L68", &strict);
    let apollo = read.iter().find(|p| p.id == project.id).unwrap();
    let read = apollo.related(sl::Project::firm).sole().on(&tx).await;
    violation("L69", read, &message);
}

/// `n_plus_one_only`: a `belongs_to` or `has_one` row is not strict, the rows of its `has_many` are (`:74`).
#[tokio::test]
async fn strict_loading__test_strict_loading_n_plus_one_only_mode_with_belongs_to() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let ship = give_ship(&tx).await;
    let part = sl::ShipPart::new()
        .set(sl::ShipPart::name, "Stern")
        .set(sl::ShipPart::ship_id, Some(ship.id));
    part.create().on(&tx).await.unwrap();

    let dev = developer(&tx).await.strict_loading_n_plus_one();
    check_held("L83", &["assert_predicate"], dev.is_strict_loading());
    let ship = dev.related(sl::Developer::ship).sole().on(&tx).await;
    let ship = ship.unwrap();
    let parts = ship.related(sl::Ship::parts).all().on(&tx).await;
    check_held("L87", &["assert_nothing_raised"], parts.is_ok());
    let parts = parts.unwrap();
    check("L92", &ship.is_strict_loading());
    let strict = !parts.is_empty() && parts.iter().all(|p| p.is_strict_loading());
    check("L93", &strict);
    let trinkets = parts[0].related(sl::ShipPart::trinkets);
    let read = trinkets.all().on(&tx).await;
    violation("L94", read, &refused("ShipPart", "Treasure", "trinkets"));
}

/// `ActiveRecord::Base.strict_loading_by_default = true`, and a model that says `false` (`:152`). The setting is the
/// process's, as in Rails; the tests of this crate run one at a time.
#[tokio::test]
async fn strict_loading__test_strict_loading_by_default_is_inheritable() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let model1 = sl::Inherits::new().unsaved(&tx).await.unwrap();
    let model2 = sl::OptsOut::new().unsaved(&tx).await.unwrap();
    let before = model1.is_strict_loading();
    loco_orm::load::set_strict_loading_by_default(true);
    let strict = (model1.is_strict_loading(), model2.is_strict_loading());
    loco_orm::load::set_strict_loading_by_default(false);
    check_held("L163", &["assert_predicate"], !before && strict.0);
    check_held("L164", &["refute_predicate"], !strict.1);
}

/// `Developer.strict_loading.first` (`:168`).
#[tokio::test]
async fn strict_loading__test_raises_if_strict_loading_and_lazy_loading() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let dev = sl::Developer::query().strict_loading().first();
    let dev = dev.on(&tx).await.unwrap().unwrap();
    check_held("L170", &["assert_predicate"], dev.is_strict_loading());
    let read = dev.related(sl::Developer::audit_logs).all().on(&tx).await;
    violation(
        "L172",
        read,
        &refused("Developer", "AuditLog", "audit_logs"),
    );
}

/// The same for a model that is strict by default (`:177`).
#[tokio::test]
async fn strict_loading__test_raises_if_strict_loading_by_default_and_lazy_loading() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let dev = by_default(&tx).await;
    check_held("L180", &["assert_predicate"], dev.is_strict_loading());
    let logs = dev.related(sl::StrictByDefault::audit_logs);
    let read = logs.all().on(&tx).await;
    violation(
        "L182",
        read,
        &refused("StrictByDefault", "AuditLog", "audit_logs"),
    );
}

/// `Developer.strict_loading.includes(:firms).first`: the loaded firm, the join rows and the ship all refuse (`:311`).
#[tokio::test]
async fn strict_loading__test_strict_loading_with_has_many_through_cascade_down_to_middle_records()
{
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let dev = developer(&tx).await;
    let firm = sl::Firm::new().set(sl::Firm::name, "NASA");
    let firm = firm.create().on(&tx).await.unwrap();
    let contract = sl::Contract::new()
        .set(sl::Contract::developer_id, Some(dev.id))
        .set(sl::Contract::company_id, Some(firm.id));
    contract.create().on(&tx).await.unwrap();

    let dev = sl::Developer::query()
        .strict_loading()
        .includes(sl::Developer::firms)
        .order(sl::Developer::id)
        .first();
    let dev = dev.on(&tx).await.unwrap().unwrap();
    check_held("L318", &["assert_predicate"], dev.is_strict_loading());
    let contracts = dev.firms()[0].related(sl::Firm::contracts);
    let read = contracts.first().on(&tx).await;
    violation("L325", read, &refused("Firm", "Contract", "contracts"));
    let read = dev.related(sl::Developer::contracts).first().on(&tx).await;
    violation(
        "L325#1",
        read,
        &refused("Developer", "Contract", "contracts"),
    );
    let read = dev.related(sl::Developer::ship).sole().on(&tx).await;
    violation("L325#2", read, &refused("Developer", "Ship", "ship"));
}

/// `dev.audit_logs.pluck(:id)` (`:344`).
#[tokio::test]
async fn strict_loading__test_on_lazy_loading_and_strict_loading_with_pluck() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let dev = by_default(&tx).await;
    let logs = dev.related(sl::StrictByDefault::audit_logs);
    let read = logs.pluck(sl::AuditLog::id).on(&tx).await;
    violation(
        "L348",
        read,
        &refused("StrictByDefault", "AuditLog", "audit_logs"),
    );
}

/// `dev.audit_logs.first` (`:442`).
#[tokio::test]
async fn strict_loading__test_raises_on_unloaded_relation_methods_if_strict_loading() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let dev = sl::Developer::query().strict_loading().first();
    let dev = dev.on(&tx).await.unwrap().unwrap();
    check_held("L444", &["assert_predicate"], dev.is_strict_loading());
    let read = dev.related(sl::Developer::audit_logs).first().on(&tx).await;
    violation(
        "L446",
        read,
        &refused("Developer", "AuditLog", "audit_logs"),
    );
}

/// The same for a model that is strict by default (`:451`).
#[tokio::test]
async fn strict_loading__test_raises_on_unloaded_relation_methods_if_strict_loading_by_default() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let dev = by_default(&tx).await;
    check_held("L454", &["assert_predicate"], dev.is_strict_loading());
    let logs = dev.related(sl::StrictByDefault::audit_logs);
    let read = logs.first().on(&tx).await;
    violation(
        "L456",
        read,
        &refused("StrictByDefault", "AuditLog", "audit_logs"),
    );
}

/// `belongs_to :strict_loading_mentor, strict_loading: true` on a plain developer (`:462`).
#[tokio::test]
async fn strict_loading__test_raises_on_lazy_loading_a_strict_loading_belongs_to_relation() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    give_mentor(&tx).await;
    let dev = developer(&tx).await;
    plain(&dev);
    let mentor = dev.related(sl::Developer::strict_loading_mentor);
    let read = mentor.sole().on(&tx).await;
    violation(
        "L468",
        read,
        &refused("Developer", "Mentor", "strict_loading_mentor"),
    );
}

/// `developer.mentor` of a model that is strict by default (`:473`).
#[tokio::test]
async fn strict_loading__test_raises_on_lazy_loading_a_belongs_to_relation_if_strict_loading_by_default(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    give_mentor(&tx).await;
    let dev = by_default(&tx).await;
    let read = dev
        .related(sl::StrictByDefault::mentor)
        .sole()
        .on(&tx)
        .await;
    violation(
        "L480",
        read,
        &refused("StrictByDefault", "Mentor", "mentor"),
    );
}

/// `has_one :strict_loading_ship, strict_loading: true` on a plain developer (`:519`).
#[tokio::test]
async fn strict_loading__test_raises_on_lazy_loading_a_strict_loading_has_one_relation() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    give_ship(&tx).await;
    let dev = developer(&tx).await;
    plain(&dev);
    let ship = dev.related(sl::Developer::strict_loading_ship);
    let read = ship.sole().on(&tx).await;
    violation(
        "L525",
        read,
        &refused("Developer", "Ship", "strict_loading_ship"),
    );
}

/// `developer.ship` of a model that is strict by default (`:530`).
#[tokio::test]
async fn strict_loading__test_raises_on_lazy_loading_a_has_one_relation_if_strict_loading_by_default(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    give_ship(&tx).await;
    let dev = by_default(&tx).await;
    let read = dev.related(sl::StrictByDefault::ship).sole().on(&tx).await;
    violation("L537", read, &refused("StrictByDefault", "Ship", "ship"));
}

/// `has_many :strict_loading_opt_audit_logs, strict_loading: true` on a plain developer (`:559`).
#[tokio::test]
async fn strict_loading__test_raises_on_lazy_loading_a_strict_loading_has_many_relation() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    give_logs(&tx).await;
    let dev = developer(&tx).await;
    plain(&dev);
    let logs = dev.related(sl::Developer::strict_loading_opt_audit_logs);
    let read = logs.first().on(&tx).await;
    violation(
        "L568",
        read,
        &refused("Developer", "AuditLog", "strict_loading_opt_audit_logs"),
    );
}

/// `developer.audit_logs.first` of a model that is strict by default (`:573`).
#[tokio::test]
async fn strict_loading__test_raises_on_lazy_loading_a_has_many_relation_if_strict_loading_by_default(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    give_logs(&tx).await;
    let dev = by_default(&tx).await;
    let logs = dev.related(sl::StrictByDefault::audit_logs);
    let read = logs.first().on(&tx).await;
    violation(
        "L583",
        read,
        &refused("StrictByDefault", "AuditLog", "audit_logs"),
    );
}

const NEVER_LOADED: &str =
    "a record read without `includes` has no loaded collection: `loaded?` is answered by the type";

/// `has_and_belongs_to_many :strict_loading_projects, strict_loading: true` on a plain developer (`:619`).
#[tokio::test]
async fn strict_loading__test_raises_on_lazy_loading_a_strict_loading_habtm_relation() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    give_project(&tx).await;
    let dev = developer(&tx).await;
    let loaded = dev
        .assoc(sl::Developer::strict_loading_projects)
        .collection()
        .loaded();
    check("L623", &loaded);
    let projects = dev.related(sl::Developer::strict_loading_projects);
    let read = projects.first().on(&tx).await;
    violation(
        "L625",
        read,
        &refused("Developer", "Project", "strict_loading_projects"),
    );
}

/// `developer.projects.first` of a model that is strict by default (`:630`).
#[tokio::test]
async fn strict_loading__test_raises_on_lazy_loading_a_habtm_relation_if_strict_loading_by_default()
{
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    give_project(&tx).await;
    let dev = by_default(&tx).await;
    let loaded = dev
        .assoc(sl::StrictByDefault::projects)
        .collection()
        .loaded();
    check("L635", &loaded);
    let read = dev
        .related(sl::StrictByDefault::projects)
        .first()
        .on(&tx)
        .await;
    violation(
        "L637",
        read,
        &refused("StrictByDefault", "Project", "projects"),
    );
}

/// `ActiveRecord.action_on_strict_loading_violation` is `:raise` until it is set (`:667`).
#[tokio::test]
async fn strict_loading__test_strict_loading_violation_raises_by_default() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let action = cx.db().action_on_strict_loading_violation();
    let raise = action == loco_orm::StrictLoadingAction::Raise;
    check_held("L668", &["assert_equal"], raise);
    let dev = developer(&tx).await;
    check_held("L671", &["refute_predicate"], !dev.is_strict_loading());
    let dev = dev.strict_loading();
    check_held("L674", &["assert_predicate"], dev.is_strict_loading());
    let read = dev.related(sl::Developer::audit_logs).all().on(&tx).await;
    violation(
        "L676",
        read,
        &refused("Developer", "AuditLog", "audit_logs"),
    );
}

/// `StrictZine.first.interests.to_a`: the model is strict by default (`:776`).
#[tokio::test]
async fn strict_loading__test_strict_loading_violations_are_ignored_on_fixtures() {
    use loco_orm::fixtures::{Fixture, Fixtures};

    let cx = Cx::new(&["strict_zines"]).await;
    let tx = cx.tx().await;
    let sets = Fixtures::new().table::<sl::StrictZine>("going_out:\n  title: Hello\n");
    let sets = sets.unwrap();
    // `create_fixtures("strict_zines")`
    sets.load().on(&tx).await.unwrap();
    // `strict_zines(:going_out)`
    let zine = sl::StrictZine::fixture(&sets, "going_out").on(&tx).await;
    let read = zine.unwrap().related(sl::StrictZine::interests).all();
    check_held(
        "L780",
        &["assert_nothing_raised"],
        read.on(&tx).await.is_ok(),
    );

    let zine = sl::StrictZine::query().order(sl::StrictZine::id).first();
    let zine = zine.on(&tx).await.unwrap().unwrap();
    let read = zine.related(sl::StrictZine::interests).all().on(&tx).await;
    violation(
        "L784",
        read,
        &refused("StrictZine", "Interest", "interests"),
    );
}
