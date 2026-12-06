//! W4: `migrations!` (SPEC §10.1) — one module per file, `all()` sorted by version.
//! The duplicate-version rejection lives in `tests/ui/w4_duplicate_version.rs`.

#![allow(clippy::unwrap_used)]

#[path = "w4_support/migrations/mod.rs"]
mod migrations;

use loco_orm::migrate::{Direction, MigrationState, Migrator};
use loco_orm::Db;

#[tokio::test]
async fn the_list_runs_in_version_order() {
    let list = migrations::all();
    assert_eq!(list.len(), 2);
    list.check_reversible().unwrap();
    assert_eq!(
        list.operations(20_260_101_000_002, Direction::Up).unwrap(),
        ["create_table w4m_posts"]
    );
    let db = Db::connect("sqlite::memory:").await.unwrap();
    let m = Migrator::new(&db, list);
    let applied = m.up().await.unwrap();
    assert_eq!(
        applied.iter().map(|a| a.name.as_str()).collect::<Vec<_>>(),
        ["create_authors", "create_posts"]
    );
    assert!(m
        .status()
        .await
        .unwrap()
        .iter()
        .all(|s| s.state == MigrationState::Applied));
    m.down(2).await.unwrap();
}
