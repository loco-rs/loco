//! `fixtures_test.rb` rows XA parked (unit XN, D3307). `ActiveRecord::Base.logger` is the process's `tracing` level
//! filter here: loading a fixture set must leave it where it was.
use std::path::PathBuf;

use loco_orm::fixtures::Fixtures;
use loco_orm_conformance::oracle::{self, check_held, check_holds};
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn fixtures__test_logger_level_invariant() {
    use loco_orm_conformance::ar::assoc::xp::Topic;
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let root: PathBuf = oracle::root().join("tests/fixture_files");
    // The level a logger with no output starts at (Rails' `Logger.new(nil).level` is DEBUG, 0): the filter in force now.
    let level = tracing::level_filters::LevelFilter::current();
    let fx = Fixtures::new()
        .table_named::<Topic>(root, "topics")
        .unwrap();
    fx.load().on(&tx).await.unwrap();
    let after = tracing::level_filters::LevelFilter::current();
    // `assert_equal level, logger.level`: the level read back is the one set before; Rails' trace has both at 0.
    check("L500", &i64::from(after != level));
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

/// The class Rails instantiates for a `parrots` row: its `parrot_sti_class`.
fn sti_class(parrot: &loco_orm_conformance::ar::assoc::xo::LiveParrot) -> serde_json::Value {
    serde_json::json!({ "__class": parrot.parrot_sti_class.as_deref().unwrap_or("Parrot") })
}

#[tokio::test]
async fn fixtures__test_supports_sti() {
    use loco_orm_conformance::ar::assoc::xo::{LiveParrot, Pirate};
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let fx = super::xo_foxy::foxy();
    fx.load().on(&tx).await.unwrap();
    let polly: LiveParrot = fx.get("polly").on(&tx).await.unwrap();
    check("L1477", &sti_class(&polly));
    let killer: Pirate = polly
        .related(LiveParrot::killer)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L1478", &killer);
}

#[tokio::test]
async fn fixtures__test_supports_sti_with_respective_files() {
    use loco_orm_conformance::ar::assoc::xo::{LiveParrot, Pirate};
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    // `fixtures :live_parrots, :dead_parrots, :pirates`: each file is the set of its own class.
    let fx = super::xo_foxy::foxy()
        .table_file::<LiveParrot>(super::xo_foxy::file("live_parrots.yml"))
        .unwrap()
        .habtm(LiveParrot::treasures)
        .table_file::<LiveParrot>(super::xo_foxy::file("dead_parrots.yml"))
        .unwrap()
        .refer(LiveParrot::killer)
        .habtm(LiveParrot::treasures);
    fx.load().on(&tx).await.unwrap();
    let dusty: LiveParrot = fx.get("dusty").on(&tx).await.unwrap();
    let deadbird: LiveParrot = fx.get("deadbird").on(&tx).await.unwrap();
    check("L1482", &sti_class(&dusty));
    check("L1483", &sti_class(&deadbird));
    let killer: Pirate = deadbird
        .related(LiveParrot::killer)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L1484", &killer);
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
    // `load_fixtures` raises ("argh"): setting the fixtures up fails, here as a template that cannot render.
    let setup = Fixtures::new()
        .with_template(|_| Err(loco_orm::Error::Configuration("argh".to_owned())))
        .table::<Topic>("one:\n  title: <%= argh %>\n")
        .map(|_| ());
    loco_orm_conformance::oracle::check_err("L1246", &setup);
    check("L1247", &open().await);
    // The teardown has nothing to roll back: a set that fails on the database (one key twice) has rolled back its own
    // transaction, and the connection still answers.
    let twice = Fixtures::new()
        .table::<Topic>("one:\n  id: 990001\n  title: a\ntwo:\n  id: 990001\n  title: b\n")
        .unwrap()
        .load_atomic()
        .on(cx.db())
        .await;
    let left = Topic::filter(Topic::id.eq(Id::new(990_001)))
        .count()
        .on(cx.db())
        .await;
    check_holds(
        "L1248",
        twice.is_err() && open().await == 0 && left.is_ok_and(|n| n == 0),
    );
    check("L1249", &open().await);
}
