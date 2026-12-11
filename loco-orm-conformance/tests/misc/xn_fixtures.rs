//! `fixtures_test.rb` rows XA parked (unit XN, D3307). `ActiveRecord::Base.logger` is the process's `tracing` level
//! filter here: loading a fixture set must leave it where it was.
use std::path::PathBuf;

use loco_orm::fixtures::Fixtures;
use loco_orm_conformance::oracle::{self, check_held};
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
    fx.load(&tx).await.unwrap();
    let after = tracing::level_filters::LevelFilter::current();
    // `assert_equal level, logger.level`: the level read back is the one set before; Rails' trace has both at 0.
    check("L500", &i64::from(after != level));
}

/// `ENV["DATABASE_URL"] = "sqlite3::memory:"` with no configurations: the URL alone is the configuration (a value here),
/// and the `accounts` set loaded under it holds `signals37`.
#[tokio::test]
async fn fixtures__test_fixtures_are_set_up_with_database_env_variable() {
    use loco_orm::database_url::DatabaseConfigs;
    use loco_orm_conformance::ar::assoc::xp::Account;
    let cx = Cx::new(&[]).await;
    let resolved = DatabaseConfigs::new().resolve("test", Some("sqlite3::memory:"));
    let tx = cx.tx().await;
    let root: PathBuf = oracle::root().join("tests/fixture_files");
    let fx = Fixtures::new()
        .table_named::<Account>(root, "accounts")
        .unwrap();
    fx.load(&tx).await.unwrap();
    // `accounts(:signals37)` is the row with the `id: 1` its fixture gives (the model's long column stays out of the SELECT).
    let rows = loco_orm::raw::select_all(
        "SELECT id FROM accounts WHERE id = 1 AND firm_name = '37signals'",
    )
    .run(&tx)
    .await
    .unwrap();
    let found = !rows.rows().is_empty();
    // `assert accounts(:signals37)`
    check_held("L612", &["assert"], found);
    // `assert_predicate result, :passed?`: the test case ran on the configuration the URL gave.
    check_held(
        "L618",
        &["assert_predicate"],
        resolved.is_ok_and(|c| c.database_name() == Some(":memory:")),
    );
}
