//! A database SeaORM migrated: every run refuses it until `Migrator::import` has carried the
//! records of `seaql_migrations` over, and the import writes nothing but `schema_migrations`.
//! SQLite always, Postgres with `ORM_PG_URL`.

use super::common;

use common::{dbs, snapshot, F};
use loco_orm::migrate::{MigrationState, Migrations, Migrator};
use loco_orm::{raw, Db, Error};

async fn exec(db: &Db, sql: &str) {
    raw::execute(sql).run().on(db).await.unwrap();
}

/// What SeaORM leaves behind: its own ledger, and tables with rows.
async fn migrated_by_seaorm(db: &Db, names: &[&str]) {
    for sql in [
        "CREATE TABLE seaql_migrations (version varchar NOT NULL PRIMARY KEY, applied_at bigint NOT NULL)",
        "CREATE TABLE users (id integer PRIMARY KEY, name varchar NOT NULL)",
        "INSERT INTO users (id, name) VALUES (1, 'ada'), (2, 'grace')",
    ] {
        exec(db, sql).await;
    }
    for (i, name) in names.iter().enumerate() {
        let at = 1_700_000_000 + i;
        exec(
            db,
            &format!("INSERT INTO seaql_migrations VALUES ('{name}', {at})"),
        )
        .await;
    }
}

const OLD: [&str; 2] = ["m20220101_000001_users", "m20230101_000001_add_bio"];

/// The app after the upgrade: the two old migrations rewritten, and a new one.
fn app() -> Migrations {
    Migrations::new()
        .add(
            20_220_101_000_001,
            "users",
            F(|s| {
                s.create_table("users", |t| {
                    t.string("name");
                });
            }),
        )
        .add(20_230_101_000_001, "add_bio", F(|_| {}))
        .add(
            20_260_101_000_001,
            "add_email",
            F(|s| {
                s.add_column("users", "email", |c| {
                    c.string().null();
                });
            }),
        )
}

/// The schema and the rows of the tables that were there before.
type Contents = (Vec<String>, Vec<(String,)>, Vec<(String, i64)>);

async fn contents(db: &Db) -> Contents {
    (
        snapshot(db).await,
        raw::query("SELECT name FROM users ORDER BY id")
            .all()
            .on(db)
            .await
            .unwrap(),
        raw::query("SELECT version, applied_at FROM seaql_migrations ORDER BY version")
            .all()
            .on(db)
            .await
            .unwrap(),
    )
}

fn assert_refused<T: std::fmt::Debug>(what: &str, result: Result<T, Error>) {
    let err = result.expect_err(what);
    assert!(
        matches!(err, Error::UnimportedMigrations { count: 2, .. }),
        "{what}: {err:?}"
    );
    assert!(
        err.to_string().contains("cargo loco db migrations import"),
        "{what}: {err}"
    );
}

#[tokio::test]
async fn every_run_refuses_before_anything_changes() {
    for db in dbs("seaorm_refuse").await {
        migrated_by_seaorm(&db, &OLD).await;
        let before = contents(&db).await;
        let migrator = Migrator::new(&db, app());

        assert_refused("check_imported", migrator.check_imported().await);
        assert_refused("up", migrator.up().await);
        assert_refused("down", migrator.down(1).await);
        assert_refused("redo", migrator.redo(1).await);
        assert_refused("reset", migrator.reset().await);
        assert_refused(
            "load_schema",
            migrator
                .load_schema(|s| {
                    s.create_table("other", |_| {});
                })
                .await,
        );
        assert_refused("status", migrator.status().await);
        assert_refused("check_pending", migrator.check_pending().await);
        assert_eq!(contents(&db).await, before);

        // An empty ledger (an earlier attempt created it) is no record either.
        exec(
            &db,
            "CREATE TABLE schema_migrations (version bigint PRIMARY KEY, name varchar(255) NOT NULL, \
             applied_at timestamp NOT NULL, dirty boolean NOT NULL DEFAULT false, \
             completed_operations integer)",
        )
        .await;
        let before = contents(&db).await;
        assert_refused("up", migrator.up().await);
        assert_refused("reset", migrator.reset().await);
        assert_eq!(contents(&db).await, before);
    }
}

#[tokio::test]
async fn import_records_the_old_migrations_and_nothing_else() {
    for db in dbs("seaorm_import").await {
        migrated_by_seaorm(&db, &OLD).await;
        let before = contents(&db).await;
        let migrator = Migrator::new(&db, app());

        let plan = migrator.import_plan().await.unwrap();
        assert_eq!(contents(&db).await, before, "the plan only reads");
        assert_eq!(plan.imported.len(), 2);
        assert_eq!(plan.pending, [(20_260_101_000_001, "add_email".to_owned())]);
        let printed = plan.to_string();
        assert!(
            printed.contains("import  m20220101_000001_users  ->  20220101000001 users"),
            "{printed}"
        );

        assert_eq!(migrator.import().await.unwrap(), plan);
        let after = contents(&db).await;
        assert_eq!((&after.1, &after.2), (&before.1, &before.2));

        let states: Vec<_> = migrator
            .status()
            .await
            .unwrap()
            .into_iter()
            .map(|s| (s.version, s.state, s.applied_at.map(|t| t.timestamp())))
            .collect();
        assert_eq!(
            states,
            [
                (
                    20_220_101_000_001,
                    MigrationState::Applied,
                    Some(1_700_000_000)
                ),
                (
                    20_230_101_000_001,
                    MigrationState::Applied,
                    Some(1_700_000_001)
                ),
                (20_260_101_000_001, MigrationState::Pending, None),
            ]
        );

        // Again: everything is recorded, nothing changes.
        let again = migrator.import().await.unwrap();
        assert_eq!((again.imported.len(), again.recorded.len()), (0, 2));
        assert_eq!(contents(&db).await, after);

        // Only the new migration runs.
        assert_eq!(migrator.up().await.unwrap().len(), 1);
        assert_eq!(contents(&db).await.1, before.1);
        assert_eq!(migrator.import().await.unwrap().recorded.len(), 2);
    }
}

#[tokio::test]
async fn an_unmatched_name_stops_the_import() {
    for db in dbs("seaorm_unmatched").await {
        migrated_by_seaorm(&db, &[OLD[0], "m20230101_000001_gone"]).await;
        let before = contents(&db).await;
        let migrator = Migrator::new(&db, app());

        let plan = migrator.import_plan().await.unwrap();
        assert_eq!(plan.unmatched, ["m20230101_000001_gone"]);
        let err = migrator.import().await.unwrap_err();
        assert!(
            matches!(&err, Error::UnmatchedMigrations { names } if names == &plan.unmatched),
            "{err:?}"
        );
        assert_eq!(contents(&db).await, before);
    }
}

#[tokio::test]
async fn a_database_seaorm_never_migrated_has_nothing_to_import() {
    for db in dbs("seaorm_none").await {
        let migrator = Migrator::new(&db, app());
        let before = snapshot(&db).await;
        let import = migrator.import().await.unwrap();
        assert!(import.imported.is_empty() && import.recorded.is_empty());
        assert_eq!(snapshot(&db).await, before);

        // An empty `seaql_migrations` is not in the way.
        exec(
            &db,
            "CREATE TABLE seaql_migrations (version varchar NOT NULL PRIMARY KEY, applied_at bigint NOT NULL)",
        )
        .await;
        assert_eq!(migrator.up().await.unwrap().len(), 3);
    }
}

/// Every form Loco 1.x wrote to `SQLite`, next to the same value as this version writes it.
#[tokio::test]
async fn columns_with_values_of_loco_1_are_named() {
    for db in dbs("seaorm_values").await {
        let sqlite = db.dialect() == loco_orm::Dialect::Sqlite;
        let blob = |hex: &str| {
            if sqlite {
                format!("x'{hex}'")
            } else {
                format!("'\\x{hex}'")
            }
        };
        let old_uuid = blob("67e5504410b1426f9247bb680e5fe0c8");
        let cases = [
            (
                "timestamp_with_timezone_text",
                "'2025-03-01T10:00:00+05:00'",
                true,
            ),
            (
                "timestamp_with_timezone_text",
                "'2026-12-23T09:16:06.478483745+00:00'",
                true,
            ),
            (
                "timestamp_with_timezone_text",
                "'2025-03-01 10:00:00+00:00'",
                true,
            ),
            (
                "timestamp_with_timezone_text",
                "'2026-12-23 09:16:06'",
                false,
            ),
            ("datetime_text", "'2025-03-01 06:30:00.250'", true),
            ("datetime_text", "'2025-03-01 06:30:00.000000'", true),
            ("datetime_text", "'2025-03-01 06:30:00.250000'", false),
            ("datetime(6)", "'2025-03-01T06:30:00'", true),
            ("time_text", "'23:59:59.500'", true),
            ("time_text", "'2000-01-01 23:59:59.500000'", false),
            ("uuid_text", old_uuid.as_str(), true),
            ("uuid_text", "'67e55044-10b1-426f-9247-bb680e5fe0c8'", false),
            // Neither form, and columns of other types.
            ("datetime_text", "'soon'", false),
            ("datetime_text", "NULL", false),
            ("varchar", "'2025-03-01T10:00:00+05:00'", false),
            ("blob", old_uuid.as_str(), false),
        ];
        let mut old = Vec::new();
        for (i, (ty, value, is_old)) in cases.iter().enumerate() {
            let ty = match (sqlite, *ty) {
                (true, ty) => ty,
                (false, "blob") => "bytea",
                (false, _) if *value == old_uuid => "bytea",
                (false, _) => "text",
            };
            exec(&db, &format!("CREATE TABLE \"t{i:02}\" (\"a b\" {ty})")).await;
            exec(
                &db,
                &format!("INSERT INTO \"t{i:02}\" VALUES (NULL), ({value})"),
            )
            .await;
            if sqlite && *is_old {
                old.push(format!("t{i:02}.a b"));
            }
        }
        let migrator = Migrator::new(&db, app());
        // No `seaql_migrations`: this is not a database of Loco 1.x.
        assert_eq!(migrator.unconverted_columns().await.unwrap(), [""; 0]);
        migrated_by_seaorm(&db, &OLD).await;
        assert_eq!(migrator.unconverted_columns().await.unwrap(), old);
    }
}
