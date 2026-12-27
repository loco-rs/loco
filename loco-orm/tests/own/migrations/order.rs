//! Which migrations run, in which order, and what a run reports.
use std::sync::{Arc, Mutex};
use std::time::Duration;

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::{type_to_sql, ColType, Compat, Event, SchemaMigration};
use loco_orm::{raw, ConnectOptions, Db, Dialect, Error};

use super::common::{dbs, pg, sqlite, NoTx, UpDown, UpOnly, F};
use super::support::{targets, File};
use super::{number, run, text, up};

fn four() -> Migrations {
    Migrations::new()
        .add(
            3,
            "three",
            F(|s| s.execute_with_down("SELECT 3", "SELECT -3")),
        )
        .add(
            1,
            "one",
            F(|s| s.execute_with_down("SELECT 1", "SELECT -1")),
        )
        .add(
            4,
            "four",
            F(|s| s.execute_with_down("SELECT 4", "SELECT -4")),
        )
        .add(
            2,
            "two",
            F(|s| s.execute_with_down("SELECT 2", "SELECT -2")),
        )
}

/// `redo` reverts the last ones and applies those again, and only those.
#[tokio::test]
async fn redo_runs_the_same_migrations_again() {
    for db in dbs("own_mg_redo").await {
        let migrator = Migrator::new(&db, four());
        migrator.up_to(3).await.unwrap();
        let ran = migrator.redo(2).await.unwrap();
        let ran: Vec<_> = ran.iter().map(|a| (a.version, a.direction)).collect();
        let (up, down) = (Direction::Up, Direction::Down);
        assert_eq!(ran, [(3, down), (2, down), (2, up), (3, up)]);
        assert_eq!(migrator.current_version().await.unwrap(), Some(3));
    }
}

#[test]
fn migrations_are_listed_in_order() {
    let all = four();
    assert_eq!((all.len(), all.is_empty()), (4, false));
    let none = Migrations::new();
    assert_eq!((none.len(), none.is_empty()), (0, true));
    let names: Vec<_> = all.list().into_iter().map(|(_, name)| name).collect();
    assert_eq!(names, ["one", "two", "three", "four"]);
    let twice = all.add(2, "again", F(|_| {})).check_reversible();
    let twice = twice.unwrap_err().to_string();
    assert!(
        twice.contains("Multiple migrations have the version number 2."),
        "{twice}"
    );
}

/// Everything a run tells its listener, in words.
async fn told(db: &Db, migrations: Migrations, direction: Direction) -> Vec<String> {
    let told = Arc::new(Mutex::new(Vec::new()));
    let log = Arc::clone(&told);
    let migrator = Migrator::new(db, migrations).on_event(move |event| {
        log.lock().unwrap().push(match event {
            Event::MigrationStarted { version, .. } => format!("start {version}"),
            Event::MigrationFinished(a) => format!("finish {}", a.version),
            Event::MigrationFailed {
                version, stopped, ..
            } => format!("fail {version} stopped={stopped}"),
            Event::MigrationUnknown { version, name } => format!("unknown {version} {name}"),
            Event::Message { line, .. } => format!("say {line}"),
            Event::OperationStarted {
                index, description, ..
            } => format!("step {index} {description}"),
            Event::OperationFinished {
                index, statements, ..
            } => format!("done {index} {statements}"),
            other => format!("{other:?}"),
        });
    });
    let _ = match direction {
        Direction::Up => migrator.up().await,
        Direction::Down => migrator.down(1).await,
    };
    told.lock().unwrap().clone()
}

/// Each step is reported when it starts, and with the number of its statements when it is done.
#[tokio::test]
async fn a_run_reports_its_steps() {
    for db in dbs("own_mg_events").await {
        let one = Migrations::new().add(
            1,
            "one",
            F(|s| {
                s.say("hello");
                s.create_table("books", |t| {
                    t.integer("a");
                    t.index("a");
                });
                s.execute("INSERT INTO books VALUES (1)");
            }),
        );
        let told = told(&db, one, Direction::Up).await;
        assert_eq!(told[0], "start 1");
        assert!(told.contains(&"say -- hello".to_owned()), "{told:?}");
        let steps: Vec<_> = told.iter().filter(|t| t.contains("books")).collect();
        assert_eq!(steps[0], "step 1 create_table books", "{told:?}");
        assert!(told.contains(&"done 1 2".to_owned()), "{told:?}");
        assert!(told.contains(&"done 2 1".to_owned()), "{told:?}");
        assert_eq!(told.last().unwrap(), "finish 1");
    }
}

/// A failure is reported, and whether the migration is recorded as stopped half way.
#[tokio::test]
async fn a_run_reports_what_failed() {
    for db in dbs("own_mg_failed").await {
        fn broken(s: &mut Schema) {
            s.execute("INSERT INTO nowhere VALUES (1)");
        }
        let whole = Migrations::new().add(1, "whole", F(broken));
        let said = told(&db, whole, Direction::Up).await;
        assert_eq!(said.last().unwrap(), "fail 1 stopped=false");
        let half = Migrations::new().add(1, "half", NoTx(broken));
        let said = told(&db, half, Direction::Up).await;
        assert_eq!(said.last().unwrap(), "fail 1 stopped=true");
    }
}

/// A recorded migration the code no longer has is reported, not counted as missing.
#[tokio::test]
async fn a_migration_the_code_lost_is_reported() {
    for db in dbs("own_mg_unknown").await {
        Migrator::new(&db, four()).up_to(2).await.unwrap();
        let one = Migrations::new().add(1, "one", F(|_| {}));
        assert_eq!(told(&db, one, Direction::Up).await, ["unknown 2 two"]);
        assert_eq!(told(&db, four(), Direction::Up).await[0], "start 3");
    }
}

/// A schema loaded with no migrations is version 0, which nobody lost.
#[tokio::test]
async fn a_schema_without_migrations_is_not_a_lost_one() {
    for db in dbs("own_mg_zero").await {
        let migrator = Migrator::new(&db, Migrations::new());
        let schema: fn(&mut Schema) = |s| {
            s.versions([]);
            s.create_table("books", |t| {
                t.id();
            });
        };
        migrator.load_schema(schema).await.unwrap();
        assert_eq!(number(&db, "SELECT count(*) FROM books").await, 0);
        assert_eq!(told(&db, Migrations::new(), Direction::Up).await, [""; 0]);
    }
}

/// `messages` can be read again; `take_messages` empties the list.
#[tokio::test]
async fn messages_are_kept_until_taken() {
    let db = sqlite().await;
    let one = Migrations::new().add(1, "one", F(|s| s.say("hello")));
    let migrator = Migrator::new(&db, one).verbose(true);
    assert!(migrator.messages().is_empty());
    migrator.up().await.unwrap();
    let read = migrator.messages();
    assert_eq!(read[1], "-- hello");
    assert_eq!(migrator.messages(), read);
    assert_eq!(migrator.take_messages(), read);
    assert!(migrator.messages().is_empty());
}

/// An empty database takes the schema first and then the migrations it does not name.
#[tokio::test]
async fn an_empty_database_is_prepared_from_the_schema() {
    fn schema(s: &mut Schema) {
        s.versions([1, 2]);
        s.create_table("books", |t| {
            t.id();
        });
    }
    for db in dbs("own_mg_prepared").await {
        let migrator = Migrator::new(&db, four());
        let nameless: fn(&mut Schema) = |s| {
            s.create_table("books", |t| {
                t.id();
            });
        };
        let refused = migrator.prepare(Some(nameless), &[]).await.unwrap_err();
        let refused = refused.to_string();
        assert!(
            refused.contains("does not say which migrations"),
            "{refused}"
        );
        assert_eq!(migrator.current_version().await.unwrap(), None);

        let first = migrator.prepare(Some(schema), &[]).await.unwrap();
        let ran: Vec<_> = first.applied.iter().map(|a| a.version).collect();
        assert!(first.first && first.loaded, "{:?}", db.dialect());
        assert_eq!(ran, [3, 4]);
        let again = migrator.prepare(Some(schema), &[]).await.unwrap();
        assert!(!again.first && !again.loaded && again.applied.is_empty());
        let names = "SELECT name FROM schema_migrations WHERE version = 2";
        assert_eq!(text(&db, names).await.as_deref(), Some("two"));
    }
    for db in dbs("own_mg_prepared_plain").await {
        let first = Migrator::new(&db, four()).prepare(None, &[]).await;
        let first = first.unwrap();
        assert!(first.first && !first.loaded);
        assert_eq!(first.applied.len(), 4);
        let more = four().add(5, "five", F(|_| {}));
        let next = Migrator::new(&db, more).prepare(None, &[]).await.unwrap();
        assert!(!next.first);
        assert_eq!(next.applied.len(), 1);
    }
}

/// The limit the app puts on its queries is not one for a migration, and is back after it.
#[tokio::test]
async fn a_migration_has_no_statement_timeout() {
    for options in targets("own_mg_timeout").await {
        let options = options.max_connections(1);
        let limited = options.statement_timeout(Some(Duration::from_millis(300)));
        let db = match Db::connect_with(limited).await {
            Err(Error::Unsupported { .. }) => continue, // SQLite has no such limit.
            db => db.unwrap(),
        };
        let show = "SELECT current_setting('statement_timeout')";
        assert_eq!(text(&db, show).await.as_deref(), Some("300ms"));
        let slow = up(&db, 1, |s| s.execute("SELECT pg_sleep(0.6)")).await;
        assert_eq!(slow.unwrap().len(), 1);
        assert_eq!(text(&db, show).await.as_deref(), Some("300ms"));
        db.close().await;
    }
}

/// While another run holds the lock a migration waits, up to its lock timeout.
#[tokio::test]
async fn a_run_waits_for_the_lock_and_gives_up() {
    let Some(db) = pg("own_mg_wait").await else {
        return;
    };
    let holder = Migrator::new(&db, Migrations::new());
    let gone = holder
        .with_advisory_lock(async |lock| {
            let one = Migrations::new().add(1, "one", F(|_| {}));
            let started = std::time::Instant::now();
            let given_up = Migrator::new(&db, one)
                .lock_timeout(Duration::from_millis(400))
                .up()
                .await
                .unwrap_err();
            assert!(matches!(given_up, Error::MigrationLocked), "{given_up}");
            assert!(started.elapsed() >= Duration::from_millis(400));
            // The lock is given up by hand: now the run gets it, once other tests are done with it.
            assert!(lock.release().await?);
            assert!(!lock.release().await?);
            let one = Migrations::new().add(1, "one", F(|_| {}));
            let ran = Migrator::new(&db, one)
                .lock_timeout(Duration::from_secs(60))
                .up()
                .await?;
            assert_eq!(ran.len(), 1);
            Ok(())
        })
        .await;
    // And the block is told that its lock was gone at the end.
    let gone = gone.unwrap_err();
    assert!(matches!(gone, Error::ConcurrentMigration), "{gone}");
}

/// On a SQLite file somebody else is writing, the lock timeout is how long a run waits.
#[tokio::test]
async fn a_run_waits_for_a_busy_sqlite_file() {
    let file = File::new("busy");
    let quick = || ConnectOptions::new(file.url()).max_connections(1);
    let writer = Db::connect_with(quick()).await.unwrap();
    let db = Db::connect_with(quick()).await.unwrap();
    up(&db, 1, |s| s.execute("SELECT 1")).await.unwrap();
    let before = number(&db, "PRAGMA busy_timeout").await;
    run(&writer, "BEGIN IMMEDIATE").await;
    let one = Migrations::new().add(2, "two", F(|_| {}));
    let started = std::time::Instant::now();
    let given_up = Migrator::new(&db, one)
        .lock_timeout(Duration::from_millis(300))
        .up()
        .await
        .unwrap_err();
    let took = started.elapsed();
    assert!(matches!(given_up, Error::MigrationLocked), "{given_up}");
    assert!(took >= Duration::from_millis(250), "{took:?}");
    assert!(took < Duration::from_secs(4), "{took:?}");
    assert_eq!(number(&db, "PRAGMA busy_timeout").await, before);
}

/// PostgreSQL 16 has no virtual columns; the migration is refused before any statement.
#[tokio::test]
async fn a_virtual_column_needs_postgresql_18() {
    let Some(db) = pg("own_mg_virtual_old").await else {
        return;
    };
    if number(&db, "SELECT current_setting('server_version_num')::bigint").await >= 180_000 {
        return;
    }
    let calls: [fn(&mut Schema); 3] = [
        |s| {
            s.create_table("books", |t| {
                t.integer("a");
                t.integer("twice").virtual_as("a * 2");
            });
        },
        |s| {
            s.add_column("shops", "twice", |c| {
                c.integer().virtual_as("a * 2");
            });
        },
        |s| {
            s.change_table_bulk("shops", |t| {
                t.integer("b").null();
                t.integer("twice").virtual_as("a * 2");
            });
        },
    ];
    run(&db, "CREATE TABLE shops (a integer)").await;
    for call in calls {
        let refused = up(&db, 1, call).await.unwrap_err().to_string();
        assert!(
            refused.contains("Specify 'stored: true' option for 'twice'"),
            "{refused}"
        );
    }
    up(&db, 1, |s| {
        s.create_table("books", |t| {
            t.integer("a");
            t.integer("twice").generated("a * 2");
        });
        s.add_column("shops", "twice", |c| {
            c.integer().generated("a * 2");
        });
    })
    .await
    .unwrap();
}

/// A migration that defines only `up` cannot be reverted; one with a `down` written by hand can,
/// whatever its `up` did.
#[tokio::test]
async fn a_way_back_written_by_hand_is_what_runs() {
    let only_up = Migrations::new().add(1, "one", UpOnly(|s| s.execute("SELECT 1")));
    let refused = only_up.check_reversible().unwrap_err();
    assert!(
        matches!(refused, Error::Irreversible { version: 1, .. }),
        "{refused}"
    );

    for db in dbs("own_mg_by_hand").await {
        let by_hand = Migrations::new()
            .add(
                1,
                "books",
                UpDown(
                    |s| {
                        s.create_table("books", |t| {
                            t.integer("a").null();
                            t.integer("b").null();
                        });
                    },
                    |s| s.drop_table("books"),
                ),
            )
            .add(
                2,
                "strict",
                UpDown(
                    |s| {
                        s.add_column("books", "c", |c| {
                            c.integer().null();
                        });
                        s.add_index("books", ["b", "c"]);
                    },
                    |s| {
                        s.execute("DELETE FROM books");
                        s.remove_index("books", ["b", "c"]);
                        s.remove_column("books", "c");
                        s.change_column_null("books", "a", false);
                    },
                ),
            );
        let migrator = Migrator::new(&db, by_hand);
        migrator.up().await.unwrap();
        run(&db, "INSERT INTO books VALUES (NULL, 1, 2)").await;
        migrator.down(1).await.unwrap();
        assert_eq!(number(&db, "SELECT count(*) FROM books").await, 0);
        let strict = raw::execute("INSERT INTO books (a) VALUES (NULL)");
        strict.run().on(&db).await.unwrap_err();
        run(&db, "INSERT INTO books VALUES (1, 2)").await;
        migrator.down(1).await.unwrap();
        run(&db, "CREATE TABLE books (id integer)").await;
    }
}

/// A migration that names its release has that release's defaults both ways.
#[test]
fn a_migration_can_name_its_release() {
    struct Old;
    impl Change for Old {
        fn change(&self, s: &mut Schema) {
            s.create_table("books", |t| {
                t.id();
            });
        }
        fn compat(&self) -> Compat {
            Compat::V5_0
        }
    }
    assert_eq!(F(|_| {}).compat(), Compat::Current);
    let old = Migrations::new().add(1, "old", Old);
    let made = old.recorded(1, Direction::Up).unwrap();
    assert!(format!("{made:?}").contains("Integer"), "{made:?}");
}

/// The table of versions Rails keeps, under any name.
#[tokio::test]
async fn a_table_of_versions_has_a_name() {
    for db in dbs("own_mg_ledger_name").await {
        let plain = SchemaMigration::new();
        assert_eq!(plain.name(), "schema_migrations");
        let ledger = SchemaMigration::new()
            .table("versions")
            .named_with("p_", "_s");
        assert_eq!(ledger.name(), "p_versions_s");
        ledger.create_table(&db).await.unwrap();
        assert!(ledger.table_exists(&db).await.unwrap());
        assert!(!plain.table_exists(&db).await.unwrap());
        ledger.create_version(&db, "7").await.unwrap();
        assert!(ledger.version_exists(&db, "7").await.unwrap());
        assert_eq!(number(&db, "SELECT count(*) FROM p_versions_s").await, 1);
        ledger.drop_table(&db).await.unwrap();
        assert!(!ledger.table_exists(&db).await.unwrap());
        ledger.drop_table(&db).await.unwrap();
    }
}

#[test]
fn a_column_type_can_be_spelled() {
    let sql = |ty, dialect| type_to_sql(&ty, dialect).unwrap();
    assert_eq!(sql(ColType::BigInt, Dialect::Postgres), "bigint");
    assert_eq!(sql(ColType::Binary, Dialect::Postgres), "bytea");
    assert_eq!(sql(ColType::Binary, Dialect::Sqlite), "blob");
    assert_eq!(
        sql(ColType::Raw("ltree".into()), Dialect::Postgres),
        "ltree"
    );
}
