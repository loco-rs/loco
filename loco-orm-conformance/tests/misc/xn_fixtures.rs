//! `fixtures_test.rb` rows XA parked (unit XN, D3307). `ActiveRecord::Base.logger` is the process's `tracing` level
//! filter here: loading a fixture set must leave it where it was.
use std::path::PathBuf;

use loco_orm::fixtures::Fixtures;
use loco_orm_conformance::oracle;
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
