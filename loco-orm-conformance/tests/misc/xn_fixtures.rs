//! `fixtures_test.rb` rows XA parked (unit XN, D3307). `ActiveRecord::Base.logger` is the process's `tracing` level
//! filter here: loading a fixture set must leave it where it was.
use std::path::PathBuf;

use loco_orm::fixtures::Fixtures;
use loco_orm_conformance::ar::assoc::xo::{Pirate, TreasureRow};
use loco_orm_conformance::oracle::{self, check_held, check_holds};
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn fixtures__test_logger_level_invariant() {
    use loco_orm_conformance::ar::assoc::xp::Topic;
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let root: PathBuf = oracle::root().join("tests/fixture_files");
    let fx = Fixtures::new()
        .table_named::<Topic>(root, "topics")
        .unwrap();
    // The logger of the statements, at the level Rails' suite has its own (DEBUG, 0). Another level is read back first,
    // to see that the number is the logger's.
    let (guard, _) =
        super::instrumentation::logged_to(loco_orm::exec::SQL_LOG_TARGET, tracing::Level::WARN);
    let warn = logger_level() == 2;
    drop(guard);
    let (_guard, _) =
        super::instrumentation::logged_to(loco_orm::exec::SQL_LOG_TARGET, tracing::Level::DEBUG);
    fx.load().on(&tx).await.unwrap();
    check("L500", &warn.then(logger_level));
}

/// `ActiveRecord::Base.logger.level`: the lowest level the logger in force takes of the statements, by Ruby's number.
fn logger_level() -> i64 {
    use loco_orm::exec::SQL_LOG_TARGET;
    use tracing::{enabled, Level};
    if enabled!(target: SQL_LOG_TARGET, Level::TRACE) {
        -1
    } else if enabled!(target: SQL_LOG_TARGET, Level::DEBUG) {
        0
    } else if enabled!(target: SQL_LOG_TARGET, Level::INFO) {
        1
    } else if enabled!(target: SQL_LOG_TARGET, Level::WARN) {
        2
    } else {
        3
    }
}

/// `ENV["DATABASE_URL"] = "sqlite3::memory:"` with no configurations: the URL alone is the configuration (a value here),
/// and the `accounts` set loaded in the database it names holds `signals37`.
#[tokio::test]
async fn fixtures__test_fixtures_are_set_up_with_database_env_variable() {
    use loco_orm::database_url::DatabaseConfigs;
    use loco_orm_conformance::ar::assoc::xp::Account;
    let _cx = Cx::new(&[]).await;
    let resolved = DatabaseConfigs::new()
        .resolve("test", Some("sqlite3::memory:"))
        .unwrap();
    let name = resolved.database_name().unwrap();
    let db = Db::connect(&format!("sqlite:{name}")).await.unwrap();
    // The table of Rails' schema that `accounts.yml` fills.
    loco_orm::raw::execute(
        "CREATE TABLE accounts (id INTEGER PRIMARY KEY AUTOINCREMENT, firm_id INTEGER, firm_name TEXT, \
         credit_limit INTEGER, status TEXT, \
         aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa INTEGER, updated_at TEXT)",
    )
    .run()
    .on(&db)
    .await
    .unwrap();
    let root: PathBuf = oracle::root().join("tests/fixture_files");
    let fx = Fixtures::new()
        .table_named::<Account>(root, "accounts")
        .unwrap();
    let loaded = fx.load_atomic().on(&db).await;
    // `assert accounts(:signals37)`
    let found = fx.get::<Account>("signals37").on(&db).await;
    let is_it = found.is_ok_and(|a| a.firm_name.as_deref() == Some("37signals"));
    check_held("L612", &["assert"], is_it);
    // `assert_predicate result, :passed?`: the test case ran on the configuration the URL gave.
    check_held(
        "L618",
        &["assert_predicate"],
        loaded.is_ok() && name == ":memory:",
    );
}

// ---- sprint batch A: STI fixtures, default scope (D3308) ------------------------------------------------------

/// The classes of `parrots` (`Parrot`, `inheritance_column = :parrot_sti_class`).
#[db_enum]
pub enum ParrotClass {
    #[stored("Parrot")]
    Parrot,
    #[stored("LiveParrot")]
    Live,
    #[stored("DeadParrot")]
    Dead,
}

#[model(table_name = "parrots", sti(column = parrot_sti_class))]
pub struct StiParrot {
    pub id: Id<StiParrot>,
    pub parrot_sti_class: Option<ParrotClass>,
}

/// `LiveParrot < Parrot`.
#[model(
    table_name = "parrots",
    sti(column = parrot_sti_class, kinds = [ParrotClass::Live], within = [StiParrot])
)]
#[has_and_belongs_to_many(treasures: TreasureRow, join_table = "parrots_treasures", foreign_key = "parrot_id", association_foreign_key = "treasure_id")]
pub struct StiLiveParrot {
    pub id: Id<StiLiveParrot>,
    pub name: Option<String>,
    pub parrot_sti_class: Option<ParrotClass>,
}

/// `DeadParrot < Parrot`: `belongs_to :killer, class_name: "Pirate"`.
#[model(
    table_name = "parrots",
    sti(column = parrot_sti_class, kinds = [ParrotClass::Dead], within = [StiParrot])
)]
#[belongs_to(killer: Pirate, foreign_key = killer_id)]
#[has_and_belongs_to_many(treasures: TreasureRow, join_table = "parrots_treasures", foreign_key = "parrot_id", association_foreign_key = "treasure_id")]
pub struct StiDeadParrot {
    pub id: Id<StiDeadParrot>,
    pub name: Option<String>,
    pub parrot_sti_class: Option<ParrotClass>,
    pub killer_id: Option<Id<Pirate>>,
}

/// `assert_kind_of`: the class the record was read as, which its row has.
fn kind(class: Option<ParrotClass>) -> serde_json::Value {
    let name = match class {
        Some(ParrotClass::Live) => "LiveParrot",
        Some(ParrotClass::Dead) => "DeadParrot",
        Some(ParrotClass::Parrot) | None => "Parrot",
    };
    serde_json::json!({ "__class": name })
}

/// `parrot.killer`.
async fn killer(tx: &Transaction<'_>, parrot: &StiDeadParrot) -> Pirate {
    let killer = parrot.related(StiDeadParrot::killer).first();
    killer.on(tx).await.unwrap().unwrap()
}

#[tokio::test]
async fn fixtures__test_supports_sti() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let fx = super::xo_foxy::foxy();
    fx.load().on(&tx).await.unwrap();
    let polly: StiDeadParrot = fx.get("polly").on(&tx).await.unwrap();
    check("L1477", &kind(polly.parrot_sti_class));
    check("L1478", &killer(&tx, &polly).await);
}

#[tokio::test]
async fn fixtures__test_supports_sti_with_respective_files() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    // `fixtures :live_parrots, :dead_parrots, :pirates`: each file is the set of its own class.
    let fx = super::xo_foxy::foxy()
        .table_file::<StiLiveParrot>(super::xo_foxy::file("live_parrots.yml"))
        .unwrap()
        .habtm(StiLiveParrot::treasures)
        .table_file::<StiDeadParrot>(super::xo_foxy::file("dead_parrots.yml"))
        .unwrap()
        .refer(StiDeadParrot::killer)
        .habtm(StiDeadParrot::treasures);
    fx.load().on(&tx).await.unwrap();
    let dusty: StiLiveParrot = fx.get("dusty").on(&tx).await.unwrap();
    let deadbird: StiDeadParrot = fx.get("deadbird").on(&tx).await.unwrap();
    check("L1482", &kind(dusty.parrot_sti_class));
    check("L1483", &kind(deadbird.parrot_sti_class));
    check("L1484", &killer(&tx, &deadbird).await);
}

#[tokio::test]
async fn fixtures__test_inserts_fixtures_excluded_by_a_default_scope() {
    use loco_orm_conformance::ar::assoc::cw::CwBulb;
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let root: PathBuf = oracle::root().join("tests/fixture_files");
    let fx = Fixtures::new()
        .table_named::<CwBulb>(root, "bulbs")
        .unwrap();
    fx.load().on(&tx).await.unwrap();
    // `Bulb.count` runs under `default_scope { where(name: "defaulty") }`; `Bulb.unscoped.count` does not.
    check("L1582", &CwBulb::query().count().on(&tx).await.unwrap());
    check("L1583", &CwBulb::unscoped().count().on(&tx).await.unwrap());
}

#[tokio::test]
async fn fixtures__test_allows_access_to_fixtures_excluded_by_a_default_scope() {
    use loco_orm_conformance::ar::assoc::cw::CwBulb;
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let root: PathBuf = oracle::root().join("tests/fixture_files");
    let fx = Fixtures::new()
        .table_named::<CwBulb>(root, "bulbs")
        .unwrap();
    fx.load().on(&tx).await.unwrap();
    // `bulbs(:special)` reads the row by id, past the default scope.
    let special: CwBulb = fx.get("special").on(&tx).await.unwrap();
    check("L1587", &special.name);
}

// ---- sprint batch B: accessor reload, join table without a model ---------------------------------------------

#[tokio::test]
async fn fixtures__test_reloading_fixtures_through_accessor_methods() {
    use loco_orm_conformance::ar::assoc::xp::Topic;
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let root: PathBuf = oracle::root().join("tests/fixture_files");
    let fx = Fixtures::new()
        .table_named::<Topic>(root, "topics")
        .unwrap();
    fx.load().on(&tx).await.unwrap();
    let first: Topic = fx.get("first").on(&tx).await.unwrap();
    check("L788", &first.title);
    // `topics(:first, true)` reloads: the accessor reads the row again, so a change made since shows.
    loco_orm::raw::execute(
        "UPDATE topics SET title = 'Fresh Topic!' WHERE title = 'The First Topic'",
    )
    .run()
    .on(&tx)
    .await
    .unwrap();
    let (again, sql) = loco_orm_conformance::sql::capture(fx.get::<Topic>("first").on(&tx)).await;
    let selects = sql
        .statements
        .iter()
        .filter(|s| s.contains("SELECT"))
        .count();
    check("L789", &i64::try_from(selects).unwrap());
    check("L790", &again.unwrap().title);
}

#[tokio::test]
async fn fixtures__test_this_should_run_cleanly() {
    use loco_orm_conformance::ar::assoc::xp::DevelopersProject;
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let root: PathBuf = oracle::root().join("tests/fixture_files");
    // `fixtures :developers_projects` with a bare `class DevelopersProject; end`: the join table loads on its own.
    let loaded = Fixtures::new()
        .table_named::<DevelopersProject>(root, "developers_projects")
        .unwrap()
        .load()
        .on(&tx)
        .await;
    check_held("L1225", &["assert"], loaded.is_ok());
}

#[tokio::test]
async fn fixtures__test_no_rollback_in_teardown_unless_transaction_active() {
    use loco_orm_conformance::ar::assoc::xp::Topic;
    let cx = Cx::new(&[]).await;
    let open = || async { i64::from(cx.db().acquire().await.unwrap().transaction_open()) };
    check("L1245", &open().await);
    // `load_fixtures` raises ("argh"): the setup fails on its connection, after a set was written.
    let one = Fixtures::new()
        .table::<Topic>("one:\n  id: 990001\n  title: a\n")
        .unwrap();
    let setup = cx
        .db()
        .transaction(async |tx| {
            one.load().on(tx).await?;
            Err::<(), _>(loco_orm::Error::Configuration("argh".to_owned()))
        })
        .await;
    loco_orm_conformance::oracle::check_err("L1246", &setup);
    check("L1247", &open().await);
    // `teardown_fixtures`: the setup has already taken back its own transaction, with the row, and the clean-up, which
    // removes the set, has nothing to roll back and raises nothing.
    let left = Topic::filter(Topic::id.eq(Id::new(990_001)))
        .count()
        .on(cx.db())
        .await
        .unwrap();
    let torn_down = Topic::filter(Topic::id.eq(Id::new(990_001)))
        .delete_all()
        .on(cx.db())
        .await;
    check_holds("L1248", left == 0 && torn_down.is_ok_and(|n| n == 0));
    check("L1249", &open().await);
}
