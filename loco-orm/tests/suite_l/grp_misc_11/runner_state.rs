//! What the runner says of a migration that failed, and what it needs from the database.

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use std::sync::{Arc, Mutex};
use std::time::Duration;

use super::common;

use common::{NoTx, F};
use loco_orm::migrate::prelude::*;
use loco_orm::migrate::{Direction, Event, Mark, MigrationState, Migrator};
use loco_orm::{raw, ConnectOptions, Db, Error};

async fn sql(db: &Db, text: &str) {
    raw::execute(text).run().on(db).await.unwrap();
}

async fn one_text(db: &Db, text: &str) -> String {
    raw::query::<(String,)>(text).one().on(db).await.unwrap().0
}

/// The URL of the schema `common::pg(schema)` made.
fn url_of(schema: &str) -> String {
    let url = std::env::var("ORM_PG_URL").unwrap();
    format!("{url}?options=-c%20search_path%3D{schema}")
}

fn posts(s: &mut Schema) {
    s.create_table("posts", |t| {
        t.id();
        t.string("title");
    });
}

fn broken(s: &mut Schema) {
    s.add_index("posts", ["title"]);
    s.execute("INSERT INTO nowhere VALUES (1)");
}

fn migrations() -> Migrations {
    Migrations::new().add(1, "posts", F(posts))
}

type Failed = (i64, String, Direction, bool);

fn recording(db: &Db, migrations: Migrations) -> (Migrator<'_>, Arc<Mutex<Vec<Failed>>>) {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let sink = seen.clone();
    let migrator = Migrator::new(db, migrations).on_event(move |event| {
        if let Event::MigrationFailed {
            version,
            name,
            direction,
            stopped,
        } = event
        {
            sink.lock()
                .unwrap()
                .push((*version, name.clone(), *direction, *stopped));
        }
    });
    (migrator, seen)
}

#[tokio::test]
async fn a_failed_migration_is_reported_with_what_is_left_of_it() {
    for db in common::dbs("runner_failed").await {
        let (migrator, seen) = recording(&db, migrations().add(2, "broken", F(broken)));
        migrator.up().await.unwrap_err();
        assert_eq!(
            seen.lock().unwrap().as_slice(),
            [(2, "broken".into(), Direction::Up, false)]
        );

        let (migrator, seen) = recording(&db, migrations().add(2, "broken", NoTx(broken)));
        migrator.up().await.unwrap_err();
        assert_eq!(
            seen.lock().unwrap().as_slice(),
            [(2, "broken".into(), Direction::Up, true)]
        );

        // The operation that ran, and the one that did not.
        let stopped = migrator.stopped(Direction::Up).await.unwrap().unwrap();
        assert_eq!((stopped.version, stopped.name.as_str()), (2, "broken"));
        assert_eq!(stopped.completed.len(), 1, "{stopped:?}");
        assert_eq!(stopped.remaining.len(), 1, "{stopped:?}");
        assert!(!stopped.nothing_ran);
    }
}

#[tokio::test]
async fn reading_the_state_creates_nothing() {
    for db in common::dbs("runner_reads").await {
        let migrator = Migrator::new(&db, migrations());
        let status = migrator.status().await.unwrap();
        assert_eq!(status[0].state, MigrationState::Pending);
        assert_eq!(migrator.current_version().await.unwrap(), None);
        assert!(matches!(
            migrator.check_pending().await.unwrap_err(),
            Error::PendingMigrations { .. }
        ));
        let ledger = match db.dialect() {
            loco_orm::Dialect::Postgres => {
                "SELECT COUNT(*) FROM pg_class WHERE oid = to_regclass('schema_migrations')"
            }
            _ => "SELECT COUNT(*) FROM sqlite_master WHERE name = 'schema_migrations'",
        };
        let (tables,) = raw::query::<(i64,)>(ledger).one().on(&db).await.unwrap();
        assert_eq!(tables, 0);
    }
}

#[tokio::test]
async fn a_role_that_may_not_create_tables_runs_nothing_and_succeeds() {
    let Some(db) = common::pg("runner_role").await else {
        return;
    };
    Migrator::new(&db, migrations()).up().await.unwrap();
    let role = format!("runner_role_{}", std::process::id());
    sql(&db, &format!("CREATE ROLE {role} LOGIN PASSWORD 'secret'")).await;
    sql(&db, &format!("GRANT USAGE ON SCHEMA runner_role TO {role}")).await;
    sql(&db, &format!("GRANT SELECT ON schema_migrations TO {role}")).await;
    let url = url_of("runner_role");
    let (_, server) = url.rsplit_once('@').unwrap();
    let limited = Db::connect(&format!("postgres://{role}:secret@{server}"))
        .await
        .unwrap();

    let migrator = Migrator::new(&limited, migrations());
    let status = migrator.status().await;
    let checked = migrator.check_pending().await;
    let up = migrator.up().await;
    limited.close().await;
    sql(&db, &format!("DROP OWNED BY {role}")).await;
    sql(&db, &format!("DROP ROLE {role}")).await;

    assert_eq!(status.unwrap()[0].state, MigrationState::Applied);
    checked.unwrap();
    assert!(up.unwrap().is_empty());
}

#[tokio::test]
async fn the_statement_timeout_of_the_app_does_not_cut_a_migration() {
    if common::pg("runner_timeout").await.is_none() {
        return;
    }
    let url = url_of("runner_timeout");
    let short = Db::connect_with(
        ConnectOptions::new(url)
            .max_connections(1)
            .statement_timeout(Some(Duration::from_millis(300))),
    )
    .await
    .unwrap();
    let before = one_text(&short, "SELECT current_setting('statement_timeout')").await;
    let slow = Migrations::new()
        .add(
            1,
            "slow",
            common::UpOnly(|s| {
                s.execute("SELECT pg_sleep(0.7)");
            }),
        )
        .add(
            2,
            "own_limit",
            common::UpOnly(|s| {
                s.execute("SET LOCAL statement_timeout = '100ms'");
                s.execute("SELECT pg_sleep(0.7)");
            }),
        );
    let migrator = Migrator::new(&short, slow);
    assert!(matches!(
        migrator.up().await.unwrap_err(),
        Error::StatementTimeout { .. }
    ));
    assert_eq!(migrator.current_version().await.unwrap(), Some(1));
    // The connection goes back to the pool as it was.
    let after = one_text(&short, "SELECT current_setting('statement_timeout')").await;
    assert_eq!(before, "300ms");
    assert_eq!(after, before);
    short.close().await;
}

#[tokio::test]
async fn the_invalid_index_of_a_failed_concurrent_build_is_found_and_dropped() {
    let Some(db) = common::pg("runner_invalid").await else {
        return;
    };
    Migrator::new(&db, migrations()).up().await.unwrap();
    sql(&db, "INSERT INTO posts (title) VALUES ('a'), ('a')").await;
    let all = || {
        migrations().add(
            2,
            "unique_title",
            F(|s| {
                s.add_index("posts", ["title"]).unique().concurrently();
            }),
        )
    };
    let migrator = Migrator::new(&db, all());
    migrator.up().await.unwrap_err();

    let stopped = migrator.stopped(Direction::Up).await.unwrap().unwrap();
    assert_eq!(stopped.invalid_indexes, ["index_posts_on_title"]);
    assert!(stopped.nothing_ran, "{stopped:?}");
    migrator.drop_invalid_indexes(&stopped).await.unwrap();
    let left = migrator.stopped(Direction::Up).await.unwrap().unwrap();
    assert!(left.invalid_indexes.is_empty(), "{left:?}");

    migrator.repair(2, Mark::Reverted).await.unwrap();
    sql(&db, "DELETE FROM posts WHERE id = 2").await;
    assert_eq!(migrator.up().await.unwrap().len(), 1);
    assert!(migrator.stopped(Direction::Up).await.unwrap().is_none());

    // A valid index of that name is never dropped.
    migrator.drop_invalid_indexes(&stopped).await.unwrap();
    let valid = "SELECT indisvalid::text FROM pg_index \
                 WHERE indexrelid = 'index_posts_on_title'::regclass";
    assert_eq!(one_text(&db, valid).await, "true");
}

#[tokio::test]
async fn processes_that_prepare_at_once_all_succeed_and_one_seeds() {
    let dir = std::env::temp_dir().join(format!("runner_prepare_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    for round in 0..8 {
        let mut urls = vec![format!(
            "sqlite://{}/{round}.sqlite?mode=rwc",
            dir.display()
        )];
        let schema = format!("runner_prepare_{round}");
        if common::pg(&schema).await.is_some() {
            urls.push(url_of(&schema));
        }
        for url in urls {
            // The first connection to a SQLite file changes its journal mode, alone.
            Db::connect(&url).await.unwrap().close().await;
            let runs = (0..4).map(|_| {
                let url = url.clone();
                tokio::spawn(async move {
                    let db = Db::connect(&url).await.unwrap();
                    let all = migrations().add(
                        2,
                        "comments",
                        F(|s| {
                            s.create_table("comments", |t| {
                                t.id();
                            });
                        }),
                    );
                    let prepared = Migrator::new(&db, all).prepare(None, &[]).await;
                    db.close().await;
                    prepared.map(|p| p.first)
                })
            });
            let mut first = 0;
            for run in runs.collect::<Vec<_>>() {
                first += usize::from(run.await.unwrap().unwrap());
            }
            assert_eq!(first, 1, "{url}");
        }
    }
    std::fs::remove_dir_all(&dir).unwrap();
}
