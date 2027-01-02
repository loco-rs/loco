//! Runs: the lock, what a run that stops leaves behind, the plan, the tables a migrator keeps.
use std::time::Duration;

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::{
    advisory_lock_id, InternalMetadata, Mark, MigrationState, RecordedOp, SchemaMigration,
    TableNames,
};
use loco_orm::{raw, ConnectOptions, Db, Dialect, Error, Result};

use super::common::{dbs, pg, pg_server_url, sqlite, NoTx, F};
use super::support::{statements, targets, File};
use super::{number, run, text, up};

/// Rails' `Zlib.crc32(name) * MIGRATOR_SALT`: a Rails process and this one exclude each other.
#[test]
fn the_lock_id_is_the_one_rails_takes() {
    assert_eq!(
        advisory_lock_id("123456789"),
        0xCBF4_3926_i64 * 2_053_462_845
    );
}

#[tokio::test]
async fn the_lock_id_is_that_of_the_connected_database() {
    let db = sqlite().await;
    let refused = Migrator::new(&db, Migrations::new())
        .advisory_lock_id()
        .await;
    let refused = refused.unwrap_err();
    assert!(matches!(refused, Error::Unsupported { .. }), "{refused}");
    if let Some(db) = pg("own_mg_lock_id").await {
        let name = text(&db, "SELECT current_database()::text").await.unwrap();
        let id = Migrator::new(&db, Migrations::new())
            .advisory_lock_id()
            .await;
        assert_eq!(id.unwrap(), advisory_lock_id(&name));
    }
}

/// A run given up half way (a timeout, Ctrl-C) stops the statement it was running and gives up its locks.
#[tokio::test]
async fn a_run_dropped_half_way_stops_its_statement() {
    const ENDLESS: &str = "INSERT INTO numbers WITH RECURSIVE n(i) AS \
         (SELECT 1 UNION ALL SELECT (i + 1) % 1000 FROM n) SELECT max(i) FROM n";
    let file = File::new("dropped");
    let mut both = targets("own_mg_dropped").await;
    both[0] = ConnectOptions::new(file.url());
    for options in both {
        let db = Db::connect_with(options.clone()).await.unwrap();
        run(&db, "CREATE TABLE numbers (n integer)").await;
        let endless = Migrations::new().add(1, "endless", F(|s| s.execute(ENDLESS)));
        let migrator = Migrator::new(&db, endless);
        let given_up = tokio::time::timeout(Duration::from_secs(1), migrator.up()).await;
        assert!(given_up.is_err(), "the run ended: {given_up:?}");

        let other = Db::connect_with(options).await.unwrap();
        let next = async {
            while let Err(e) = up(&other, 2, |s| s.execute("INSERT INTO numbers VALUES (1)")).await
            {
                assert!(matches!(e, Error::MigrationLocked), "{e:?}");
            }
        };
        let next = tokio::time::timeout(Duration::from_secs(20), next).await;
        assert!(next.is_ok(), "{:?}: still running", db.dialect());
    }
}

/// So does one given up between two statements.
#[tokio::test]
async fn a_dropped_run_gives_up_the_lock() {
    let Some(db) = pg("own_mg_lock").await else {
        return;
    };
    let migrator = Migrator::new(&db, Migrations::new());
    let held = migrator.with_advisory_lock(async |_| std::future::pending::<Result<()>>().await);
    let held = tokio::time::timeout(Duration::from_secs(1), held).await;
    assert!(held.is_err(), "{held:?}");

    // The lock is the whole database's, so tests of this binary take it in turn.
    let other = Db::connect(&pg_server_url().unwrap()).await.unwrap();
    let id = migrator.advisory_lock_id().await.unwrap();
    let mine = "SELECT count(*) FROM pg_locks l JOIN pg_stat_activity a USING (pid) \
         WHERE l.locktype = 'advisory' AND l.granted AND a.state = 'idle' \
         AND (l.classid::bigint << 32) + l.objid::bigint = ";
    let gone = async {
        while number(&other, &format!("{mine}{id}")).await > 0 {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    };
    let gone = tokio::time::timeout(Duration::from_secs(20), gone).await;
    assert!(gone.is_ok(), "the lock is still held");
}

/// A refused run gives its connection back as it was, not closed.
#[tokio::test]
async fn a_refused_run_keeps_the_connection() {
    for options in targets("own_mg_refused").await {
        let db = Db::connect_with(options.max_connections(1)).await.unwrap();
        run(&db, "CREATE TEMP TABLE kept (id integer)").await;
        run(&db, "CREATE TABLE seaql_migrations (version varchar NOT NULL PRIMARY KEY, applied_at bigint NOT NULL)").await;
        run(
            &db,
            "INSERT INTO seaql_migrations VALUES ('m20220101_000001_users', 1700000000)",
        )
        .await;
        let refused = up(&db, 1, |_| {}).await.unwrap_err();
        assert!(
            matches!(refused, Error::UnimportedMigrations { count: 1, .. }),
            "{refused}"
        );
        assert_eq!(number(&db, "SELECT count(*) FROM kept").await, 0);
    }
}

#[tokio::test]
async fn seaorm_records_are_carried_over() {
    for db in dbs("own_mg_import").await {
        run(&db, "CREATE TABLE seaql_migrations (version varchar NOT NULL PRIMARY KEY, applied_at bigint NOT NULL)").await;
        run(
            &db,
            "INSERT INTO seaql_migrations VALUES ('m20220101_000001_users', 1700000000)",
        )
        .await;
        let all = Migrations::new()
            .add(
                20_220_101_000_001,
                "users",
                F(|s| s.execute("not run again")),
            )
            .add(20_230_101_000_001, "posts", F(|_| {}));
        let migrator = Migrator::new(&db, all);
        let import = migrator.import().await.unwrap();
        assert_eq!(import.imported.len(), 1);
        assert_eq!(import.pending, [(20_230_101_000_001, "posts".to_owned())]);
        let ran = migrator.up().await.unwrap();
        assert_eq!(ran.len(), 1, "only the new one");
    }
}

/// Every migration runs in a transaction, unless it opts out or builds an index concurrently.
#[tokio::test]
async fn a_migration_that_fails_half_way_leaves_nothing() {
    for db in dbs("own_mg_half").await {
        let half = up(&db, 1, |s| {
            s.create_table("first", |t| {
                t.id();
            });
            s.execute("INSERT INTO nowhere VALUES (1)");
        });
        half.await.unwrap_err();
        let first = raw::execute("SELECT * FROM first").run().on(&db).await;
        assert!(first.is_err(), "{:?}: the table stayed", db.dialect());
    }
}

#[tokio::test]
async fn the_plan_is_what_would_run() {
    let db = sqlite().await;
    let all = || {
        Migrations::new()
            .add(
                1,
                "tags",
                F(|s| {
                    s.create_table("tags", |t| {
                        t.string("name");
                    });
                }),
            )
            .add(
                2,
                "raw",
                NoTx(|s| s.execute_with_down("SELECT 1", "SELECT 2")),
            )
            .add(
                3,
                "by_name",
                F(|s| {
                    s.add_index("tags", ["name"]).concurrently();
                }),
            )
    };
    let heads = |lines: &[String]| -> Vec<String> {
        let heads = lines.iter().filter(|l| l.starts_with("-- "));
        heads.cloned().collect()
    };
    let migrator = Migrator::new(&db, all());
    let plan = migrator.plan(Direction::Up, Dialect::Postgres).unwrap();
    assert_eq!(
        heads(&plan),
        [
            "-- 1 tags",
            "-- 2 raw (outside a transaction)",
            "-- 3 by_name (outside a transaction)"
        ]
    );
    assert!(plan[1].starts_with("CREATE TABLE \"tags\""), "{plan:?}");
    let plan = migrator.plan(Direction::Down, Dialect::Sqlite).unwrap();
    assert_eq!(
        plan,
        [
            "-- 3 by_name",
            "DROP INDEX \"index_tags_on_name\"",
            "-- 2 raw (outside a transaction)",
            "SELECT 2",
            "-- 1 tags",
            "DROP TABLE \"tags\""
        ]
    );
}

#[test]
fn what_a_migration_declares_can_be_read_back() {
    let all = Migrations::new().add(
        1,
        "tags",
        F(|s| {
            s.create_table_if_not_exists("tags", |t| {
                t.string("name");
            });
            s.create_table("posts", |t| {
                t.id();
            });
        }),
    );
    let made = all.recorded(1, Direction::Up).unwrap();
    let made: Vec<_> = made
        .iter()
        .map(|op| match op {
            RecordedOp::CreateTable(t) => (t.name.as_str(), t.if_not_exists),
            other => panic!("{other:?}"),
        })
        .collect();
    assert_eq!(made, [("tags", true), ("posts", false)]);
}

/// A database with tables no migration made is not one to load a schema into.
#[tokio::test]
async fn preparing_a_database_with_foreign_tables_is_refused() {
    for db in dbs("own_mg_prepare").await {
        run(&db, "CREATE TABLE strangers (id integer)").await;
        run(&db, "CREATE TABLE known (id integer)").await;
        let migrator = Migrator::new(&db, Migrations::new().add(1, "one", F(|_| {})));
        let refused = migrator.prepare(None, &["known"]).await.unwrap_err();
        assert!(
            matches!(&refused, Error::UnrecordedDatabase { tables, .. } if tables == &["strangers"]),
            "{refused:?}"
        );
        let left = raw::query::<(i64,)>("SELECT count(*) FROM schema_migrations")
            .one()
            .on(&db)
            .await;
        assert!(left.is_err(), "a refusal creates no table");
        migrator
            .prepare(None, &["known", "strangers"])
            .await
            .unwrap();
    }
}

/// The affixes of the app's tables are on the migrator's two tables too.
#[tokio::test]
async fn the_tables_a_migrator_keeps_take_the_affixes() {
    for db in dbs("own_mg_affixes").await {
        let migrations = Migrations::new().add(1, "one", F(|_| {}));
        let migrator = Migrator::new(&db, migrations)
            .environment("staging")
            .table_names(&TableNames::new("p_", "_s"));
        migrator.up().await.unwrap();
        assert_eq!(
            number(&db, "SELECT count(*) FROM p_schema_migrations_s").await,
            1
        );
        let sql = "SELECT value FROM p_ar_internal_metadata_s WHERE key = 'environment'";
        assert_eq!(text(&db, sql).await.as_deref(), Some("staging"));
    }
}

#[tokio::test]
async fn internal_metadata_can_be_emptied() {
    for db in dbs("own_mg_metadata").await {
        let metadata = InternalMetadata::new();
        metadata.delete_all_entries(&db).await.unwrap();
        metadata.create_table(&db).await.unwrap();
        metadata.set(&db, "color", "red").await.unwrap();
        assert_eq!(
            metadata.get(&db, "color").await.unwrap().as_deref(),
            Some("red")
        );
        metadata.delete_all_entries(&db).await.unwrap();
        assert_eq!(metadata.get(&db, "color").await.unwrap(), None);
    }
}

#[tokio::test]
async fn deleting_a_version_says_whether_it_was_there() {
    for db in dbs("own_mg_version").await {
        let versions = SchemaMigration::new();
        versions.create_table(&db).await.unwrap();
        versions.create_version(&db, "7").await.unwrap();
        assert!(!versions.delete_version(&db, "8").await.unwrap());
        assert!(versions.delete_version(&db, "7").await.unwrap());
        assert!(!versions.version_exists(&db, "7").await.unwrap());
    }
}

/// A migration takes SQLite's write lock before it reads, so nothing changes under it.
#[tokio::test]
async fn a_migration_locks_a_sqlite_database_first() {
    let db = sqlite().await;
    let sent = statements(&db);
    up(&db, 1, |s| s.execute("SELECT 1")).await.unwrap();
    assert!(sent.count("BEGIN IMMEDIATE") > 0, "{:?}", sent.all());
    assert_eq!(sent.count("BEGIN"), sent.count("BEGIN IMMEDIATE"));
}

/// A migration without a transaction that fails half way is dirty until someone says what became of it.
#[tokio::test]
async fn a_dirty_migration_is_repaired_by_hand() {
    for db in dbs("own_mg_dirty").await {
        let broken = Migrations::new().add(
            1,
            "broken",
            NoTx(|s| {
                s.execute("CREATE TABLE half (id integer)");
                s.execute("INSERT INTO nowhere VALUES (1)");
            }),
        );
        let migrator = Migrator::new(&db, broken);
        let state = async || migrator.status().await.unwrap()[0].state;
        migrator.up().await.unwrap_err();
        assert_eq!(state().await, MigrationState::Dirty);
        let unknown = migrator.repair(99, Mark::Applied).await.unwrap_err();
        assert!(matches!(unknown, Error::Configuration(_)), "{unknown}");
        migrator.repair(1, Mark::Applied).await.unwrap();
        assert_eq!(state().await, MigrationState::Applied);
        migrator.repair(1, Mark::Reverted).await.unwrap();
        assert_eq!(state().await, MigrationState::Pending);
    }
}

/// A schema dump records the migrations it names; a newer one still runs.
#[tokio::test]
async fn a_schema_records_the_versions_it_names() {
    for db in dbs("own_mg_dump").await {
        let all = Migrations::new()
            .add(1, "books", F(|_| {}))
            .add(2, "shops", F(|_| {}))
            .add(3, "later", F(|_| {}));
        let migrator = Migrator::new(&db, all);
        let schema: fn(&mut Schema) = |s| {
            s.versions([1, 2]);
            s.create_table("books", |t| {
                t.id();
            });
        };
        migrator.load_schema(schema).await.unwrap();
        let states: Vec<_> = migrator.status().await.unwrap();
        let states: Vec<_> = states.iter().map(|s| s.state).collect();
        let (applied, pending) = (MigrationState::Applied, MigrationState::Pending);
        assert_eq!(states, [applied, applied, pending], "{:?}", db.dialect());
        assert_eq!(number(&db, "SELECT count(*) FROM books").await, 0);
    }
}

/// `reset` drops what is there, whoever made it, and starts again.
#[tokio::test]
async fn a_reset_drops_every_table_and_view() {
    for db in dbs("own_mg_reset").await {
        let migrator = Migrator::new(
            &db,
            Migrations::new().add(
                1,
                "books",
                F(|s| {
                    s.create_table("books", |t| {
                        t.id();
                    });
                }),
            ),
        );
        migrator.up().await.unwrap();
        run(&db, "INSERT INTO books (id) VALUES (1)").await;
        run(&db, "CREATE TABLE \"odd \"\"name\" (id integer)").await;
        run(&db, "CREATE VIEW seen AS SELECT * FROM books").await;
        assert_eq!(migrator.reset().await.unwrap().len(), 1);
        assert_eq!(number(&db, "SELECT count(*) FROM books").await, 0);
        for gone in ["\"odd \"\"name\"", "seen"] {
            let sql = format!("SELECT * FROM {gone}");
            let left = raw::execute(&sql).run().on(&db).await;
            assert!(left.is_err(), "{:?}: {gone} stayed", db.dialect());
        }
    }
}

#[tokio::test]
async fn a_reset_drops_a_partitioned_table() {
    let Some(db) = pg("own_mg_reset_partitioned").await else {
        return;
    };
    let migrator = Migrator::new(
        &db,
        Migrations::new().add(
            1,
            "events",
            F(|s| {
                s.execute("CREATE TABLE events (id bigint, at date NOT NULL) PARTITION BY RANGE (at)");
                s.execute("CREATE TABLE events_old PARTITION OF events FOR VALUES FROM ('2026-01-01') TO ('2027-01-01')");
            }),
        ),
    );
    migrator.up().await.unwrap();
    run(&db, "INSERT INTO events VALUES (1, '2026-02-02')").await;
    assert_eq!(migrator.reset().await.unwrap().len(), 1);
    assert_eq!(number(&db, "SELECT count(*) FROM events").await, 0);
}

/// The schemas the migrations made go with a reset; one that was there before stays.
#[tokio::test]
async fn a_reset_drops_the_schemas_the_migrations_made() {
    let Some((db, _)) = super::common::pg_database("own_mg_reset_schemas").await else {
        return;
    };
    run(&db, "CREATE SCHEMA shared").await;
    run(&db, "CREATE TABLE shared.kept (id bigint)").await;
    let migrator = Migrator::new(
        &db,
        Migrations::new()
            .add(
                1,
                "schemas",
                F(|s| {
                    s.create_schema("billing");
                    s.create_table("billing.invoices", |t| {
                        t.id();
                    });
                    s.create_schema_if_not_exists("made");
                    s.create_table("made.things", |t| {
                        t.id();
                    });
                    s.create_schema_if_not_exists("shared");
                }),
            )
            .add(2, "rename", F(|s| s.rename_schema("billing", "accounts")))
            .add(
                3,
                "asks",
                F(|s| {
                    if s.column_exists("accounts.invoices", "id") {
                        s.create_schema("asked");
                    }
                    s.on(Dialect::Sqlite, |s| s.create_schema("elsewhere"));
                }),
            ),
    );
    migrator.up().await.unwrap();
    run(&db, "INSERT INTO accounts.invoices (id) VALUES (1)").await;
    run(&db, "INSERT INTO shared.kept VALUES (1)").await;
    run(&db, "CREATE SCHEMA elsewhere").await;
    for _ in 0..2 {
        assert_eq!(migrator.reset().await.unwrap().len(), 3);
    }
    let rows = "SELECT count(*) FROM accounts.invoices";
    assert_eq!(number(&db, rows).await, 0);
    assert_eq!(number(&db, "SELECT count(*) FROM shared.kept").await, 1);
    let others = "SELECT count(*) FROM pg_namespace WHERE nspname IN ('asked', 'elsewhere')";
    assert_eq!(number(&db, others).await, 2);
}

/// An imported migration that got another name since is still known by its version.
#[tokio::test]
async fn an_imported_migration_may_be_renamed() {
    for db in dbs("own_mg_renamed").await {
        run(&db, "CREATE TABLE seaql_migrations (version varchar NOT NULL PRIMARY KEY, applied_at bigint NOT NULL)").await;
        run(
            &db,
            "INSERT INTO seaql_migrations VALUES ('m20220101_000001_users', 1700000000)",
        )
        .await;
        let named = |name| Migrations::new().add(20_220_101_000_001, name, F(|_| {}));
        Migrator::new(&db, named("users")).import().await.unwrap();
        run(&db, "UPDATE schema_migrations SET name = 'people'").await;
        let renamed = Migrator::new(&db, named("people"));
        renamed.check_imported().await.unwrap();
        assert!(renamed.up().await.unwrap().is_empty());
    }
}

/// The progress lines of a run, as Rails prints them: 79 characters wide.
#[tokio::test]
async fn a_verbose_run_says_what_it_does() {
    let db = sqlite().await;
    let one = Migrations::new().add(7, "create_posts", F(|s| s.execute("SELECT 1")));
    let migrator = Migrator::new(&db, one).verbose(true);
    migrator.up().await.unwrap();
    let lines = migrator.take_messages();
    let start = "== 7 CreatePosts: migrating ";
    assert_eq!(lines[0], format!("{start:=<79}"));
    assert!(
        lines[1].starts_with("== 7 CreatePosts: migrated ("),
        "{lines:?}"
    );
    assert_eq!(lines[1].len(), 79);
}

#[test]
fn the_operations_of_a_migration_can_be_listed() {
    let one = Migrations::new().add(
        1,
        "one",
        F(|s| {
            s.add_column("posts", "title", |c| {
                c.string();
            });
        }),
    );
    let of = |direction| one.operations(1, direction).unwrap();
    assert_eq!(of(Direction::Up), ["add_column posts.title"]);
    assert_eq!(of(Direction::Down), ["remove_column posts.title"]);
}

#[tokio::test]
async fn the_recorded_versions_can_be_read() {
    for db in dbs("own_mg_versions").await {
        let ledger = SchemaMigration::new().table("text_versions");
        ledger.create_table(&db).await.unwrap();
        for version in ["3", "20"] {
            ledger.create_version(&db, version).await.unwrap();
        }
        assert_eq!(ledger.versions(&db).await.unwrap(), ["20", "3"]);
    }
}

/// An imported database is recognised by the name of a migration too, whatever its version; another
/// name does not count.
#[tokio::test]
async fn an_imported_database_is_recognised_by_name() {
    for db in dbs("own_mg_known").await {
        run(&db, "CREATE TABLE seaql_migrations (version varchar NOT NULL PRIMARY KEY, applied_at bigint NOT NULL)").await;
        up(&db, 5, |s| s.execute("SELECT 1")).await.unwrap();
        for (name, known) in [("users", false), ("change", true)] {
            run(&db, "DELETE FROM seaql_migrations").await;
            run(
                &db,
                &format!(
                    "INSERT INTO seaql_migrations VALUES ('m20220101_000001_{name}', 1700000000)"
                ),
            )
            .await;
            let next = up(&db, 5, |s| s.execute("SELECT 1")).await;
            assert_eq!(next.is_ok(), known, "{name}: {next:?}");
        }
    }
}

/// The time of a value is that of its last change; writing the same again is none.
#[tokio::test]
async fn internal_metadata_knows_when_a_value_changed() {
    for db in dbs("own_mg_metadata_time").await {
        let metadata = InternalMetadata::new();
        assert_eq!(metadata.updated_at(&db, "color").await.unwrap(), None);
        metadata.create_table(&db).await.unwrap();
        assert_eq!(metadata.updated_at(&db, "color").await.unwrap(), None);
        metadata.set(&db, "color", "red").await.unwrap();
        run(
            &db,
            "UPDATE ar_internal_metadata SET updated_at = '2020-01-02 03:04:05'",
        )
        .await;
        let at = async || metadata.updated_at(&db, "color").await.unwrap().unwrap();
        metadata.set(&db, "color", "red").await.unwrap();
        assert_eq!(at().await.to_string(), "2020-01-02 03:04:05");
        metadata.set(&db, "color", "blue").await.unwrap();
        assert!(at().await.to_string().as_str() > "2026", "{}", at().await);
    }
}

/// A database other migrations made is not a new one.
#[tokio::test]
async fn a_database_with_recorded_versions_is_not_new() {
    for db in dbs("own_mg_not_new").await {
        up(&db, 1, |s| s.create_table("books", |t| _ = t.id()))
            .await
            .unwrap();
        let prepared = Migrator::new(&db, Migrations::new())
            .prepare(None, &[])
            .await
            .unwrap();
        assert!(!prepared.first);
        assert_eq!(prepared.applied.len(), 0);
    }
}

/// What is printed of a migrator names its migrations.
#[tokio::test]
async fn a_migrator_can_be_printed() {
    let db = sqlite().await;
    let one = Migrations::new().add(7, "make_books", F(|_| {}));
    let printed = format!("{:?}", Migrator::new(&db, one));
    assert!(
        printed.starts_with("Migrator") && printed.contains("7 make_books"),
        "{printed}"
    );
}

fn steps(versions: &[i64]) -> Migrations {
    let nothing: fn(&mut Schema) = |s| s.execute("SELECT 1");
    versions
        .iter()
        .fold(Migrations::new(), |all, v| all.add(*v, "step", F(nothing)))
}

/// `forward` applies the next ones after the latest applied, the first ones when there is none.
#[tokio::test]
async fn forward_counts_from_the_latest_migration() {
    for db in dbs("own_mg_forward").await {
        let all = Migrator::new(&db, steps(&[1, 2, 5, 7, 9]));
        let ran = async |n: u32| -> Vec<i64> {
            let applied = all.forward(n).await.unwrap();
            applied.iter().map(|a| a.version).collect()
        };
        assert_eq!(ran(0).await, [0_i64; 0], "{:?}", db.dialect());
        assert_eq!(ran(1).await, [1], "{:?}", db.dialect());
        assert_eq!(ran(1).await, [2]);
        assert_eq!(ran(0).await, [0_i64; 0]);
        assert_eq!(ran(1).await, [5]);
        assert_eq!(ran(u32::MAX).await, [7, 9]);
        assert_eq!(ran(1).await, [0_i64; 0]);
        let behind = Migrator::new(&db, steps(&[1, 2])).forward(1).await;
        assert!(
            matches!(behind, Err(Error::UnknownMigrationVersion { version: 9 })),
            "{behind:?}"
        );
    }
}

/// One error for several databases names what is pending in each.
#[tokio::test]
async fn pending_migrations_of_several_databases_are_one_error() {
    let (one, two) = (sqlite().await, sqlite().await);
    let migrators = [
        Migrator::new(&one, steps(&[1, 3])),
        Migrator::new(&two, steps(&[2])),
    ];
    let pending = Migrator::check_all_pending(&migrators).await;
    assert!(
        matches!(&pending, Err(Error::PendingMigrations { versions, .. }) if *versions == [1, 3, 2]),
        "{pending:?}"
    );
    migrators[0].up().await.unwrap();
    let pending = Migrator::check_all_pending(&migrators).await;
    assert!(
        matches!(&pending, Err(Error::PendingMigrations { versions, .. }) if *versions == [2]),
        "{pending:?}"
    );
    migrators[1].up().await.unwrap();
    Migrator::check_all_pending(&migrators).await.unwrap();
}
