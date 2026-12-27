//! The runner (SPEC §10.4) — versions table, status, `up_to`/`down_to`/`redo`/`reset`,
//! irreversible operations, failed and non-transactional migrations, the lock,
//! events and `plan`. SQLite always, Postgres with `ORM_PG_URL`.

#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines
)]

use super::common;
use super::scratch;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use common::{dbs, snapshot, NoTx, UpDown, UpOnly, F};
use loco_orm::migrate::prelude::*;
use loco_orm::migrate::{Event, Mark, MigrationState, Migrator};
use loco_orm::{raw, Db, Error};

fn authors(s: &mut Schema) {
    s.create_table("authors", |t| {
        t.id();
        t.string("name");
    });
}

fn posts(s: &mut Schema) {
    s.create_table("posts", |t| {
        t.id();
        t.references("author_id", "authors");
        t.string("title");
    });
}

fn tags(s: &mut Schema) {
    s.create_table("tags", |t| {
        t.id();
        t.string("label");
    });
}

fn three() -> Migrations {
    Migrations::new()
        .add(20, "create_posts", F(posts))
        .add(10, "create_authors", F(authors))
        .add(30, "create_tags", F(tags))
}

async fn user_tables(db: &Db) -> Vec<String> {
    snapshot(db)
        .await
        .into_iter()
        .filter(|l| !l.contains("schema_migrations"))
        .collect()
}

/// The Postgres migration lock is keyed on the database alone (Rails' `crc32(current_database)`),
/// and these tests share one: those that hold it, or time how long the next runner waits for it,
/// take turns.
static ADVISORY: scratch::Serial = scratch::Serial::new("w4_runner_ADVISORY");

async fn count(db: &Db, sql: &str) -> i64 {
    let (n,): (i64,) = raw::query(sql).one().on(db).await.unwrap();
    n
}

#[tokio::test]
async fn up_status_down_redo_reset() {
    for db in dbs("w4_run_basic").await {
        let m = Migrator::new(&db, three());
        let status = m.status().await.unwrap();
        assert_eq!(status.len(), 3);
        assert!(status.iter().all(|s| s.state == MigrationState::Pending));
        assert_eq!(status[0].version, 10);

        let applied = m.up_to(20).await.unwrap();
        assert_eq!(
            applied.iter().map(|a| a.version).collect::<Vec<_>>(),
            [10, 20]
        );
        assert!(applied.iter().all(|a| a.direction == Direction::Up));
        let status = m.status().await.unwrap();
        assert_eq!(status[1].state, MigrationState::Applied);
        assert!(status[1].applied_at.is_some());
        assert_eq!(status[2].state, MigrationState::Pending);

        // Nothing pending is a no-op.
        assert_eq!(m.up_to(20).await.unwrap().len(), 0);
        assert_eq!(m.up().await.unwrap().len(), 1);
        assert_eq!(m.up().await.unwrap().len(), 0);

        let redone = m.redo(2).await.unwrap();
        assert_eq!(
            redone
                .iter()
                .map(|a| (a.version, a.direction))
                .collect::<Vec<_>>(),
            [
                (30, Direction::Down),
                (20, Direction::Down),
                (20, Direction::Up),
                (30, Direction::Up)
            ]
        );

        let down = m.down_to(10).await.unwrap();
        assert_eq!(down.iter().map(|a| a.version).collect::<Vec<_>>(), [30, 20]);
        assert_eq!(
            count(&db, "SELECT COUNT(*) FROM schema_migrations").await,
            1
        );

        m.up().await.unwrap();
        raw::execute("INSERT INTO authors (name) VALUES ('a')")
            .run()
            .on(&db)
            .await
            .unwrap();
        let reset = m.reset().await.unwrap();
        assert_eq!(reset.len(), 3);
        assert_eq!(count(&db, "SELECT COUNT(*) FROM authors").await, 0);
        assert_eq!(
            count(&db, "SELECT COUNT(*) FROM schema_migrations").await,
            3
        );

        assert_eq!(m.down(10).await.unwrap().len(), 3);
        assert!(user_tables(&db).await.is_empty());
    }
}

#[tokio::test]
async fn missing_and_late_merged_versions() {
    for db in dbs("w4_run_missing").await {
        Migrator::new(&db, three()).up_to(10).await.unwrap();
        Migrator::new(&db, three()).up().await.unwrap();
        // Version 30 is applied, then disappears from the code.
        let fewer = Migrations::new()
            .add(10, "create_authors", F(authors))
            .add(20, "create_posts", F(posts))
            .add(
                15,
                "late",
                F(|s| {
                    s.add_index("authors", "name");
                }),
            );
        let m = Migrator::new(&db, fewer);
        let status = m.status().await.unwrap();
        let found: Vec<(i64, MigrationState)> =
            status.iter().map(|s| (s.version, s.state)).collect();
        assert_eq!(
            found,
            [
                (10, MigrationState::Applied),
                (15, MigrationState::Pending),
                (20, MigrationState::Applied),
                (30, MigrationState::Missing)
            ]
        );
        assert_eq!(status[3].name, "create_tags");
        // Missing does not block up; the late version runs.
        let applied = m.up().await.unwrap();
        assert_eq!(applied.len(), 1);
        assert_eq!(applied[0].version, 15);
        // Reverting a missing version is refused.
        let err = m.down(1).await.unwrap_err();
        assert!(matches!(err, Error::Configuration(_)), "{err:?}");
    }
}

#[tokio::test]
async fn irreversible_fails_before_any_statement() {
    type Op = fn(&mut Schema);
    let cases: [(Op, &str); 6] = [
        (|s| s.drop_table("tags"), "drop_table tags"),
        (
            |s| s.remove_column("tags", "label"),
            "remove_column tags.label",
        ),
        (
            |s| s.add_enum_value("w4_kind", "c"),
            "add_enum_value w4_kind.c",
        ),
        (
            |s| s.execute("UPDATE tags SET label = 'x'"),
            "execute UPDATE tags SET label = 'x'",
        ),
        (
            |s| {
                s.change_column("tags", "label", |c| {
                    c.text();
                });
            },
            "change_column tags.label",
        ),
        (
            |s| {
                // The first inverse to run is the last operation's: it is checked
                // before the reversible one runs.
                s.add_column("tags", "extra", |c| {
                    c.integer().null();
                });
                s.drop_table("authors");
            },
            "drop_table authors",
        ),
    ];
    for (i, (op, description)) in cases.into_iter().enumerate() {
        for db in dbs(&format!("w4_run_irrev_{i}")).await {
            let migrations = Migrations::new()
                .add(
                    1,
                    "base",
                    F(|s| {
                        s.create_enum("w4_kind", ["a", "b"]);
                        tags(s);
                        authors(s);
                    }),
                )
                .add(2, "op", F(op));
            let err = migrations.check_reversible().unwrap_err();
            assert!(
                matches!(&err, Error::Irreversible { version: 2, operation, .. } if operation == description),
                "{err:?}"
            );
            let m = Migrator::new(&db, migrations);
            m.up().await.unwrap();
            let before = snapshot(&db).await;
            let err = m.down(1).await.unwrap_err();
            assert!(
                matches!(&err, Error::Irreversible { version: 2, operation, .. } if operation == description),
                "{err:?}"
            );
            assert_eq!(snapshot(&db).await, before);
            assert_eq!(
                count(&db, "SELECT COUNT(*) FROM schema_migrations").await,
                2
            );
        }
    }
}

#[tokio::test]
async fn up_only_and_up_down() {
    for db in dbs("w4_run_updown").await {
        let migrations = Migrations::new().add(1, "authors", F(authors)).add(
            2,
            "up_only",
            UpOnly(|s| {
                s.add_index("authors", "name");
            }),
        );
        assert!(matches!(
            migrations.check_reversible(),
            Err(Error::Irreversible { version: 2, .. })
        ));
        let m = Migrator::new(&db, migrations);
        m.up().await.unwrap();
        assert!(matches!(
            m.down(1).await,
            Err(Error::Irreversible { version: 2, .. })
        ));

        let migrations = Migrations::new().add(1, "authors", F(authors)).add(
            2,
            "explicit",
            UpDown(
                |s| s.execute("INSERT INTO authors (name) VALUES ('seed')"),
                |s| s.execute("DELETE FROM authors WHERE name = 'seed'"),
            ),
        );
        migrations.check_reversible().unwrap();
        assert_eq!(
            migrations.operations(2, Direction::Up).unwrap(),
            ["execute INSERT INTO authors (name) VALUES ('seed')"]
        );
        let m = Migrator::new(&db, migrations);
        m.down(5).await.unwrap();
        m.up().await.unwrap();
        assert_eq!(count(&db, "SELECT COUNT(*) FROM authors").await, 1);
        m.down(1).await.unwrap();
        assert_eq!(count(&db, "SELECT COUNT(*) FROM authors").await, 0);
    }
}

#[tokio::test]
async fn failed_migration_leaves_no_trace() {
    for db in dbs("w4_run_failed").await {
        let migrations = three().add(
            40,
            "broken",
            F(|s| {
                s.add_column("tags", "weight", |c| {
                    c.integer().null();
                });
                s.execute("THIS IS NOT SQL");
            }),
        );
        let m = Migrator::new(&db, migrations);
        let err = m.up().await.unwrap_err();
        assert!(matches!(err, Error::Database(_)), "{err:?}");
        // The first three stay applied; the failed one left nothing.
        assert_eq!(
            count(&db, "SELECT COUNT(*) FROM schema_migrations").await,
            3
        );
        assert!(!snapshot(&db).await.iter().any(|l| l.contains("weight")));
        let status = m.status().await.unwrap();
        assert_eq!(status[3].state, MigrationState::Pending);
    }
}

#[tokio::test]
async fn non_transactional_dirty_and_repair() {
    for db in dbs("w4_run_dirty").await {
        let migrations = Migrations::new().add(1, "tags", F(tags)).add(
            2,
            "no_tx",
            NoTx(|s| {
                s.add_index("tags", "label");
                s.execute("THIS IS NOT SQL");
            }),
        );
        let m = Migrator::new(&db, migrations);
        let err = m.up().await.unwrap_err();
        assert!(matches!(err, Error::Database(_)), "{err:?}");
        let status = m.status().await.unwrap();
        assert_eq!(status[1].state, MigrationState::Dirty);
        // The first operation stays done and is reported.
        assert!(snapshot(&db)
            .await
            .iter()
            .any(|l| l.contains("index_tags_on_label")));
        for err in [m.up().await.unwrap_err(), m.down(1).await.unwrap_err()] {
            assert!(
                matches!(
                    err,
                    Error::MigrationDirty {
                        version: 2,
                        completed_operations: 1
                    }
                ),
                "{err:?}"
            );
        }
        assert!(matches!(
            m.repair(99, Mark::Applied).await,
            Err(Error::Configuration(_))
        ));
        m.repair(2, Mark::Applied).await.unwrap();
        assert_eq!(m.status().await.unwrap()[1].state, MigrationState::Applied);
        m.repair(2, Mark::Reverted).await.unwrap();
        assert_eq!(m.status().await.unwrap()[1].state, MigrationState::Pending);

        // A non-transactional migration that succeeds leaves a clean row.
        let fixed = Migrations::new().add(1, "tags", F(tags)).add(
            2,
            "no_tx",
            NoTx(|s| {
                s.add_column("tags", "weight", |c| {
                    c.integer().null();
                });
            }),
        );
        let m = Migrator::new(&db, fixed);
        m.up().await.unwrap();
        assert_eq!(m.status().await.unwrap()[1].state, MigrationState::Applied);
        m.down(1).await.unwrap();
        assert_eq!(m.status().await.unwrap()[1].state, MigrationState::Pending);
    }
}

#[tokio::test]
async fn duplicate_versions_are_refused() {
    let db = common::sqlite().await;
    let migrations = Migrations::new()
        .add(1, "a", F(tags))
        .add(1, "b", F(authors));
    assert!(matches!(
        Migrator::new(&db, migrations).up().await,
        Err(Error::Configuration(_))
    ));
}

#[tokio::test]
async fn bad_definitions_fail_before_any_statement() {
    let db = common::sqlite().await;
    let migrations = Migrations::new().add(
        1,
        "bad",
        F(|s| {
            s.create_table("ok_table", |t| {
                t.id();
            });
            s.add_column("ok_table", "untyped", |_| {});
        }),
    );
    let err = Migrator::new(&db, migrations).up().await.unwrap_err();
    assert!(
        matches!(&err, Error::Configuration(m) if m.contains("no type")),
        "{err:?}"
    );
    assert!(user_tables(&db).await.is_empty());
}

#[tokio::test]
async fn events_in_order() {
    for db in dbs("w4_run_events").await {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let log = seen.clone();
        let m = Migrator::new(&db, three()).on_event(move |e| {
            let line = match e {
                Event::MigrationStarted {
                    version, direction, ..
                } => format!("start {version} {direction:?}"),
                Event::MigrationFinished(a) => format!("finish {}", a.version),
                Event::OperationStarted {
                    version,
                    index,
                    description,
                } => format!("op {version} {index} {description}"),
                Event::OperationFinished { version, index, .. } => {
                    format!("done {version} {index}")
                }
                _ => "other".to_owned(),
            };
            log.lock().unwrap().push(line);
        });
        m.up_to(10).await.unwrap();
        assert_eq!(
            *seen.lock().unwrap(),
            [
                "start 10 Up",
                "op 10 0 create_table authors",
                "done 10 0",
                "finish 10"
            ]
        );
    }
}

#[tokio::test]
async fn plan_without_a_database() {
    let migrations = three().add(
        40,
        "change",
        F(|s| {
            s.change_column_null("tags", "label", true);
            s.add_index("tags", "label").concurrently();
        }),
    );
    // `plan` never touches the database.
    let db = common::sqlite().await;
    let m = Migrator::new(&db, migrations);
    let sqlite = m.plan(Direction::Up, Dialect::Sqlite).unwrap();
    assert_eq!(sqlite[0], "-- 10 create_authors");
    assert!(
        sqlite
            .iter()
            .any(|l| l.starts_with("CREATE TABLE \"tags__new\"")),
        "{sqlite:#?}"
    );
    assert!(sqlite.iter().any(|l| l == "-- 40 change"));
    let pg = m.plan(Direction::Up, Dialect::Postgres).unwrap();
    assert!(
        pg.iter()
            .any(|l| l == "-- 40 change (outside a transaction)"),
        "{pg:#?}"
    );
    assert!(pg
        .iter()
        .any(|l| l == "ALTER TABLE \"tags\" ALTER COLUMN \"label\" DROP NOT NULL"));
    assert!(pg.iter().any(|l| l.contains("CREATE INDEX CONCURRENTLY")));
    let down = m.plan(Direction::Down, Dialect::Postgres).unwrap();
    assert_eq!(down[0], "-- 40 change (outside a transaction)");
    assert_eq!(down.last().unwrap(), "DROP TABLE \"authors\"");
}

#[tokio::test]
async fn sqlite_lock_times_out() {
    let path = scratch::path(format!("w4_lock_{}.db", std::process::id()));
    let _ = std::fs::remove_file(&path);
    let url = format!("sqlite://{}?mode=rwc", path.display());
    let db = Db::connect(&url).await.unwrap();
    let holder = db.acquire().await.unwrap();
    raw::execute("BEGIN IMMEDIATE")
        .run()
        .on(&holder)
        .await
        .unwrap();
    let other = Db::connect(&url).await.unwrap();
    let m = Migrator::new(&other, three()).lock_timeout(Duration::from_millis(200));
    let err = m.up().await.unwrap_err();
    assert!(matches!(err, Error::MigrationLocked), "{err:?}");
    raw::execute("ROLLBACK").run().on(&holder).await.unwrap();
    assert_eq!(m.up().await.unwrap().len(), 3);
    drop(holder);
    db.close().await;
    other.close().await;
    let _ = std::fs::remove_file(&path);
}

#[tokio::test]
async fn postgres_lock_times_out() {
    // The migrator's lock is the database's: migrations of other tests would hold it too.
    let Some((db, _)) = common::pg_database("w4_run_lock").await else {
        return;
    };
    let holder = db.acquire().await.unwrap();
    // Rails' lock id: `crc32(current_database) * MIGRATOR_SALT`.
    let id = Migrator::new(&db, three())
        .advisory_lock_id()
        .await
        .unwrap();
    let (got,): (bool,) = raw::query(&format!("SELECT pg_try_advisory_lock({id})"))
        .one()
        .on(&holder)
        .await
        .unwrap();
    assert!(got);
    let m = Migrator::new(&db, three()).lock_timeout(Duration::from_millis(300));
    assert!(matches!(m.up().await, Err(Error::MigrationLocked)));
    let (released,): (bool,) = raw::query(&format!("SELECT pg_advisory_unlock({id})"))
        .one()
        .on(&holder)
        .await
        .unwrap();
    assert!(released);
    assert_eq!(m.up().await.unwrap().len(), 3);
}

#[tokio::test]
async fn two_runners_apply_once() {
    let _turn = ADVISORY.lock().await;
    for db in dbs("w4_run_two").await {
        if db.dialect() == Dialect::Sqlite {
            // One in-memory connection: the runners queue on the pool instead.
            continue;
        }
        let a = Migrator::new(&db, three());
        let b = Migrator::new(&db, three());
        let (ra, rb) = tokio::join!(a.up(), b.up());
        assert_eq!(ra.unwrap().len() + rb.unwrap().len(), 3);
        assert_eq!(
            count(&db, "SELECT COUNT(*) FROM schema_migrations").await,
            3
        );
    }
}

struct Sql(Vec<&'static str>);

impl Change for Sql {
    fn up(&self, s: &mut Schema) {
        for q in &self.0 {
            s.execute(q);
        }
    }
}

/// One-connection pools: a SQLite file (removed when the guard drops), and Postgres in a schema
/// of its own.
async fn one_connection(name: &str) -> (scratch::Scratch, Vec<(Db, &'static str)>) {
    let path = scratch::path(format!("{name}_{}.db", std::process::id()));
    let _ = std::fs::remove_file(&path);
    let url = format!("sqlite://{}?mode=rwc", path.display());
    let mut out = vec![(
        Db::connect_with(loco_orm::ConnectOptions::new(&url).max_connections(1))
            .await
            .unwrap(),
        "WITH RECURSIVE c(x) AS (SELECT 1 UNION ALL SELECT x + 1 FROM c WHERE x < 300000000) \
         SELECT count(*) FROM c",
    )];
    if let Some(db) = common::pg(name).await {
        db.close().await;
        let url = common::pg_server_url().unwrap();
        let sep = if url.contains('?') { '&' } else { '?' };
        let url = format!("{url}{sep}options=-c%20search_path%3D{name}");
        let db = Db::connect_with(loco_orm::ConnectOptions::new(&url).max_connections(1))
            .await
            .unwrap();
        out.push((db, "SELECT pg_sleep(30)"));
    }
    (path, out)
}

/// A run dropped mid-statement stops that statement: the next borrower of the one
/// connection runs a query the cancel must not reach, and the next runner takes the lock at once
/// instead of waiting for the dead run's statement to end.
#[tokio::test]
async fn dropped_run_stops_its_statement() {
    let _turn = ADVISORY.lock().await;
    let (_file, dbs) = one_connection("w4_run_dropped").await;
    for (db, slow) in dbs {
        let m = Migrations::new()
            .add(1, "slow", Sql(vec!["CREATE TABLE fm_1 (id bigint)", slow]))
            .add(2, "next", Sql(vec!["CREATE TABLE fm_2 (id bigint)"]));
        let run = tokio::spawn({
            let db = db.clone();
            async move { Migrator::new(&db, m).up().await.map(|_| ()) }
        });
        tokio::time::sleep(Duration::from_millis(400)).await;
        run.abort();
        let _ = run.await;
        let started = std::time::Instant::now();
        let probe = match db.dialect() {
            Dialect::Postgres => "SELECT CAST(pg_sleep(0.3) AS text) IS NULL",
            _ => "SELECT 1",
        };
        raw::execute(probe).run().on(&db).await.unwrap();
        let rerun = Migrations::new()
            .add(1, "slow", Sql(vec!["CREATE TABLE fm_1 (id bigint)"]))
            .add(2, "next", Sql(vec!["CREATE TABLE fm_2 (id bigint)"]));
        let applied = Migrator::new(&db, rerun)
            .lock_timeout(Duration::from_secs(10))
            .up()
            .await
            .unwrap();
        assert_eq!(applied.len(), 2, "{:?}", db.dialect());
        let waited = started.elapsed();
        assert!(
            waited < Duration::from_secs(1),
            "{:?}: the next runner waited {waited:?}",
            db.dialect()
        );
        db.close().await;
    }
}
