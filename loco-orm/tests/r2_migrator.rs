//! R2: the migrator gaps — `down` records only `down` (it does not replay `up`),
//! unknown target versions, `Migrator::run`, `check_pending`, and the statement
//! hook. SQLite always, Postgres with `ORM_PG_URL`.

#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines
)]

#[path = "w4_support/common.rs"]
mod common;

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use common::{dbs, snapshot, UpDown, F};
use loco_orm::migrate::prelude::*;
use loco_orm::migrate::{MigrationState, Migrator};
use loco_orm::Error;

/// Counts how often each of its methods is recorded.
#[derive(Clone, Default)]
struct Counted {
    up: Arc<AtomicUsize>,
    down: Arc<AtomicUsize>,
    change: Arc<AtomicUsize>,
    body: Option<fn(&mut Schema)>,
    hand_written: bool,
}

impl Counted {
    fn change(body: fn(&mut Schema)) -> Self {
        Self {
            body: Some(body),
            ..Self::default()
        }
    }

    fn reset(&self) {
        for n in [&self.up, &self.down, &self.change] {
            n.store(0, Ordering::SeqCst);
        }
    }

    fn calls(&self) -> [usize; 3] {
        [&self.up, &self.down, &self.change].map(|n| n.load(Ordering::SeqCst))
    }
}

impl Change for Counted {
    fn change(&self, s: &mut Schema) {
        self.change.fetch_add(1, Ordering::SeqCst);
        if let Some(body) = self.body {
            body(s);
        }
    }

    fn up(&self, s: &mut Schema) {
        self.up.fetch_add(1, Ordering::SeqCst);
        if !self.hand_written {
            self.change(s);
        }
    }

    fn down(&self, s: &mut Schema) {
        self.down.fetch_add(1, Ordering::SeqCst);
        if !self.hand_written {
            s.revert(|s| self.change(s));
        }
    }
}

fn things(s: &mut Schema) {
    s.create_table("things", |t| {
        t.id();
        t.string("name");
    });
}

fn add_extra(s: &mut Schema) {
    s.add_column("things", "extra", |c| {
        c.integer();
    });
}

#[tokio::test]
async fn down_records_only_down() {
    for db in dbs("r2_down_only").await {
        // `down` of a `change` migration whose inverse rebuilds the table on SQLite
        // (remove_column): the catalog comes from the inverse, not from `up`.
        let counted = Counted::change(add_extra);
        let m = Migrator::new(
            &db,
            Migrations::new()
                .add(1, "things", F(things))
                .add(2, "extra", counted.clone()),
        );
        let before = {
            m.up_to(1).await.unwrap();
            snapshot(&db).await
        };
        m.up().await.unwrap();
        counted.reset();
        assert_eq!(m.down(1).await.unwrap().len(), 1);
        assert_eq!(counted.calls(), [0, 1, 1], "{:?}", db.dialect());
        assert_eq!(snapshot(&db).await, before, "{:?}", db.dialect());

        // A hand-written migration with no operations: `down` records `down` once.
        let mock = Counted {
            hand_written: true,
            ..Counted::default()
        };
        let m = Migrator::new(&db, Migrations::new().add(3, "mock", mock.clone()));
        m.up().await.unwrap();
        mock.reset();
        m.down(1).await.unwrap();
        assert_eq!(mock.calls(), [0, 1, 0], "{:?}", db.dialect());
    }
}

#[tokio::test]
async fn hand_written_down_without_inverse_falls_back_to_up() {
    for db in dbs("r2_down_fallback").await {
        let m = Migrator::new(
            &db,
            Migrations::new().add(1, "things", F(things)).add(
                2,
                "extra",
                UpDown(add_extra, |s| s.remove_column("things", "extra")),
            ),
        );
        m.up_to(1).await.unwrap();
        let before = snapshot(&db).await;
        m.up().await.unwrap();
        m.down(1).await.unwrap();
        assert_eq!(snapshot(&db).await, before, "{:?}", db.dialect());
    }
}

#[tokio::test]
async fn plan_down_on_postgres_needs_no_catalog() {
    let counted = Counted::change(add_extra);
    let m = Migrations::new()
        .add(1, "things", F(things))
        .add(2, "extra", counted.clone());
    let db = common::sqlite().await;
    let plan = Migrator::new(&db, m)
        .plan(Direction::Down, Dialect::Postgres)
        .unwrap();
    assert_eq!(
        plan,
        [
            "-- 2 extra",
            r#"ALTER TABLE "things" DROP COLUMN "extra""#,
            "-- 1 things",
            r#"DROP TABLE "things""#,
        ]
    );
    assert_eq!(counted.calls(), [0, 1, 1]);
}

fn three() -> Migrations {
    Migrations::new()
        .add(1, "things", F(things))
        .add(2, "extra", F(add_extra))
        .add(
            4,
            "more",
            F(|s| {
                s.add_index("things", "name");
            }),
        )
}

#[tokio::test]
async fn unknown_target_version() {
    for db in dbs("r2_unknown").await {
        let m = Migrator::new(&db, three());
        for bad in [3, -1, 5] {
            let up = m.up_to(bad).await;
            assert!(
                matches!(up, Err(Error::UnknownMigrationVersion { version }) if version == bad),
                "{up:?}"
            );
            let down = m.down_to(bad).await;
            assert!(matches!(down, Err(Error::UnknownMigrationVersion { .. })));
        }
        assert_eq!(
            Error::UnknownMigrationVersion { version: 3 }.to_string(),
            "no migration with version number 3"
        );
        // Nothing ran.
        assert!(m
            .status()
            .await
            .unwrap()
            .iter()
            .all(|s| s.state == MigrationState::Pending));
        // 0 is the empty schema: valid for up_to and down_to.
        assert!(m.up_to(0).await.unwrap().is_empty());
        assert_eq!(m.up_to(2).await.unwrap().len(), 2);
        assert_eq!(m.down_to(0).await.unwrap().len(), 2);
    }
}

#[tokio::test]
async fn run_one_migration() {
    for db in dbs("r2_run").await {
        let m = Migrator::new(&db, three());
        // Out of order: only 2 needs `things`, so apply 1 first.
        assert!(matches!(
            m.run(0, Direction::Up).await,
            Err(Error::UnknownMigrationVersion { version: 0 })
        ));
        assert!(matches!(
            m.run(3, Direction::Down).await,
            Err(Error::UnknownMigrationVersion { version: 3 })
        ));
        assert_eq!(m.run(1, Direction::Up).await.unwrap().unwrap().version, 1);
        assert!(m.run(1, Direction::Up).await.unwrap().is_none());
        assert_eq!(m.run(4, Direction::Up).await.unwrap().unwrap().version, 4);
        let states: Vec<MigrationState> =
            m.status().await.unwrap().iter().map(|s| s.state).collect();
        assert_eq!(
            states,
            [
                MigrationState::Applied,
                MigrationState::Pending,
                MigrationState::Applied
            ]
        );
        assert!(m.run(2, Direction::Down).await.unwrap().is_none());
        assert_eq!(m.run(4, Direction::Down).await.unwrap().unwrap().version, 4);
        let states: Vec<MigrationState> =
            m.status().await.unwrap().iter().map(|s| s.state).collect();
        assert_eq!(
            states,
            [
                MigrationState::Applied,
                MigrationState::Pending,
                MigrationState::Pending
            ]
        );
    }
}

#[tokio::test]
async fn check_pending() {
    for db in dbs("r2_pending").await {
        let m = Migrator::new(&db, three());
        let err = m.check_pending().await.unwrap_err();
        assert!(
            matches!(&err, Error::PendingMigrations { versions } if versions == &[1, 2, 4]),
            "{err:?}"
        );
        assert_eq!(
            err.to_string(),
            "migrations are pending; run them before continuing: 1 2 4"
        );
        m.up_to(2).await.unwrap();
        assert!(matches!(
            m.check_pending().await,
            Err(Error::PendingMigrations { versions }) if versions == [4]
        ));
        m.up().await.unwrap();
        m.check_pending().await.unwrap();
    }
}

// The guide's example (docs/guide/migrations.md §5), verbatim.
async fn guide_boot(db: &loco_orm::Db, all: Migrations) -> loco_orm::Result<()> {
    use loco_orm::prelude::*;
    match Migrator::new(db, all).check_pending().await {
        Ok(()) => {}
        Err(Error::PendingMigrations { versions }) => {
            eprintln!("run `cargo loco db migrate` first: {versions:?} pending");
        }
        Err(other) => return Err(other),
    }
    Ok(())
}

#[tokio::test]
async fn guide_check_pending_example() {
    let db = common::sqlite().await;
    guide_boot(&db, three()).await.unwrap();
    Migrator::new(&db, three()).up().await.unwrap();
    guide_boot(&db, three()).await.unwrap();
}
