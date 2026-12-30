//! A database `SeaORM` migrated: what is recorded over, and the values it left in another form.
use loco_orm::migrate::prelude::*;
use loco_orm::{Db, Error};

use super::common::{dbs, pg, sqlite, F};
use super::run;

async fn seaorm(db: &Db, names: &[&str]) {
    run(db, "CREATE TABLE seaql_migrations (version varchar NOT NULL PRIMARY KEY, applied_at bigint NOT NULL)").await;
    for name in names {
        let row = format!("INSERT INTO seaql_migrations VALUES ('{name}', 1700000000)");
        run(db, &row).await;
    }
}

fn app() -> Migrations {
    Migrations::new()
        .add(20_220_101_000_001, "users", F(|_| {}))
        .add(20_220_101_000_002, "notes", F(|_| {}))
        .add(20_240_101_000_000, "later", F(|_| {}))
}

/// The migrator of a command looks for `seaql_migrations` until it knows there is none.
#[tokio::test]
async fn a_command_looks_once_for_the_records_of_1_x() {
    for db in dbs("own_mg_once").await {
        let looks = |sent: &super::support::Log| sent.count("SELECT 1");
        let migrator = Migrator::new(&db, app()).for_one_command();
        migrator.check_imported().await.unwrap();
        let sent = super::support::statements(&db);
        migrator.check_imported().await.unwrap();
        assert!(migrator.unconverted_columns().await.unwrap().is_empty());
        assert_eq!(looks(&sent), 0, "{:?}", sent.all());

        // One that found it goes on to refuse, and so does another migrator.
        seaorm(&db, &["m20220101_000001_users"]).await;
        let migrator = Migrator::new(&db, app()).for_one_command();
        for _ in 0..2 {
            let refused = migrator.check_imported().await.unwrap_err();
            assert!(matches!(refused, Error::UnimportedMigrations { .. }));
        }
    }
}

/// The plan names every row and every migration; `import` records them once.
#[tokio::test]
async fn an_import_says_what_it_does() {
    for db in dbs("own_mg_import").await {
        let migrator = Migrator::new(&db, app());
        assert_eq!(
            migrator.import_plan().await.unwrap().to_string(),
            "seaql_migrations records no migrations: nothing to import"
        );
        migrator.check_imported().await.unwrap();

        seaorm(&db, &["m20220101_000001_users", "m20220101_000002_notes"]).await;
        let refused = migrator.check_imported().await.unwrap_err();
        assert!(
            matches!(refused, Error::UnimportedMigrations { count: 2, .. }),
            "{refused:?}"
        );
        let pending = "   pending  20240101000000 later  (`db migrate` runs it)";
        let plan = migrator.import_plan().await.unwrap().to_string();
        let plan: Vec<_> = plan.lines().collect();
        assert_eq!(
            plan,
            [
                "    import  m20220101_000001_users  ->  20220101000001 users",
                "    import  m20220101_000002_notes  ->  20220101000002 notes",
                pending
            ]
        );
        assert_eq!(migrator.import().await.unwrap().imported.len(), 2);
        migrator.check_imported().await.unwrap();
        let plan = migrator.import_plan().await.unwrap().to_string();
        let plan: Vec<_> = plan.lines().collect();
        assert_eq!(
            plan,
            [
                "  recorded  m20220101_000001_users",
                "  recorded  m20220101_000002_notes",
                pending
            ]
        );
        let ran = migrator.up().await.unwrap();
        assert_eq!(ran.len(), 1);
    }
}

/// The app went back to Loco 1.x, which applied one more: running it again would do its work twice.
#[tokio::test]
async fn what_1x_applied_after_the_import_is_imported_too() {
    for db in dbs("own_mg_import_again").await {
        seaorm(&db, &["m20220101_000001_users", "m20220101_000002_notes"]).await;
        let first = Migrations::new()
            .add(20_220_101_000_001, "users", F(|_| {}))
            .add(20_220_101_000_002, "notes", F(|_| {}));
        let migrator = Migrator::new(&db, first);
        migrator.import().await.unwrap();
        // Rolled back here: nothing is left to carry over.
        assert_eq!(migrator.down(1).await.unwrap().len(), 1);
        migrator.check_imported().await.unwrap();
        assert_eq!(migrator.up().await.unwrap().len(), 1);

        let row = "INSERT INTO seaql_migrations VALUES ('m20240101_000000_later', 1700000001)";
        run(&db, row).await;
        let migrator = Migrator::new(&db, app());
        let status = migrator.status().await.map(|_| ());
        let up = migrator.up().await.map(|_| ());
        for refused in [migrator.check_imported().await, status, up] {
            let refused = refused.unwrap_err();
            assert!(
                matches!(&refused, Error::UnimportedMigrations { missing, .. }
                    if *missing == ["m20240101_000000_later"]),
                "{refused:?}"
            );
            let said = refused.to_string();
            assert!(
                said.contains("does not record m20240101_000000_later."),
                "{said}"
            );
        }
        assert_eq!(migrator.import().await.unwrap().imported.len(), 1);
        assert_eq!(migrator.up().await.unwrap().len(), 0);
    }
}

/// A number after the first word belongs to the name, not to the version.
#[tokio::test]
async fn a_name_with_a_number_is_read_whole() {
    for db in dbs("own_mg_import_number").await {
        seaorm(&db, &["m20220101_000001_add_2_columns"]).await;
        let all = Migrations::new().add(20_220_101_000_001, "add_2_columns", F(|_| {}));
        let done = Migrator::new(&db, all).import().await.unwrap();
        assert_eq!(done.imported.len(), 1);
    }
}

/// A row that stands for no migration in the code stops the import, and is named.
#[tokio::test]
async fn an_import_of_a_migration_the_app_lost_is_refused() {
    for db in dbs("own_mg_import_lost").await {
        seaorm(
            &db,
            &["m20220101_000001_users", "m20230101_000001_gone", "by_hand"],
        )
        .await;
        let migrator = Migrator::new(&db, app());
        let plan = migrator.import_plan().await.unwrap().to_string();
        for name in ["m20230101_000001_gone", "by_hand"] {
            let line =
                format!(" unmatched  {name}  (no migration with this version and name in the app)");
            assert!(plan.contains(&line), "{plan}");
        }
        let refused = migrator.import().await.unwrap_err();
        let Error::UnmatchedMigrations { mut names } = refused else {
            panic!("{refused:?}");
        };
        names.sort();
        assert_eq!(names, ["by_hand", "m20230101_000001_gone"]);
        migrator.check_imported().await.unwrap_err();
    }
}

/// The columns with a date, time or UUID as Loco 1.x wrote it. One value is enough, and a value in
/// the form of today is not reported.
#[tokio::test]
async fn columns_in_the_old_form_are_listed() {
    let db = sqlite().await;
    let migrator = Migrator::new(&db, app());
    run(
        &db,
        "CREATE TABLE visits (id integer, made_at timestamp_with_timezone_text, \
         left_at datetime_text, opens time_text, code uuid_text, note text)",
    )
    .await;
    let old = async || migrator.unconverted_columns().await.unwrap();
    let set = async |column: &str, value: &str| {
        run(&db, &format!("UPDATE visits SET {column} = {value}")).await;
    };
    run(&db, "INSERT INTO visits (id) VALUES (1)").await;
    set("made_at", "'2024-01-02T03:04:05.123456+00:00'").await;
    assert_eq!(old().await, [""; 0], "Loco 1.x did not make this database");
    seaorm(&db, &["m20220101_000001_users"]).await;
    assert_eq!(old().await, ["visits.made_at"]);

    for (value, is_old) in [
        ("'2024-01-02 03:04:05'", false),
        ("'2024-01-02 03:04:05.123456'", false),
        ("'2024-01-02 03:04:05.123'", true),
        ("'2024-01-02 03:04:05.000000'", true),
        ("'2024-01-02 03:04:05 +00:00'", true),
        ("'2024-01-02T03:04:05'", true),
        ("'not a time at all, no'", false),
        ("NULL", false),
    ] {
        set("made_at", value).await;
        assert_eq!(!old().await.is_empty(), is_old, "{value}");
    }
    set("left_at", "'2024-01-02T03:04:05'").await;
    set("opens", "'03:04:05'").await;
    set("code", "zeroblob(16)").await;
    set("note", "'2024-01-02T03:04:05'").await;
    assert_eq!(
        old().await,
        ["visits.left_at", "visits.opens", "visits.code"]
    );
    // One row in the old form among others.
    run(
        &db,
        "INSERT INTO visits (id, left_at) VALUES (2, '2024-01-02 03:04:05')",
    )
    .await;
    set("opens", "'2000-01-01 03:04:05'").await;
    set("code", "'0190163d-8694-739b-aea5-966c26f8ad91'").await;
    run(&db, "UPDATE visits SET left_at = NULL WHERE id = 1").await;
    assert_eq!(old().await, [""; 0]);
    run(&db, "UPDATE visits SET code = zeroblob(16) WHERE id = 2").await;
    assert_eq!(old().await, ["visits.code"]);
}

/// PostgreSQL has types for them.
#[tokio::test]
async fn a_postgresql_database_has_no_old_form() {
    let Some(db) = pg("own_mg_no_old_form").await else {
        return;
    };
    seaorm(&db, &["m20220101_000001_users"]).await;
    run(&db, "CREATE TABLE visits (made_at timestamptz)").await;
    run(&db, "INSERT INTO visits VALUES (now())").await;
    let migrator = Migrator::new(&db, app());
    assert_eq!(migrator.unconverted_columns().await.unwrap(), [""; 0]);
}

/// The dates of the migrator's own table are not the app's to convert.
#[tokio::test]
async fn the_ledger_is_not_listed() {
    let db = sqlite().await;
    seaorm(&db, &["m20220101_000001_users"]).await;
    let migrator = Migrator::new(&db, app());
    migrator.import().await.unwrap();
    migrator.up().await.unwrap();
    let columns = "SELECT count(*) FROM pragma_table_info('schema_migrations') \
                   WHERE lower(type) LIKE '%time%'";
    assert!(super::number(&db, columns).await > 0);
    run(
        &db,
        "UPDATE schema_migrations SET applied_at = '2024-01-02T03:04:05Z'",
    )
    .await;
    assert_eq!(migrator.unconverted_columns().await.unwrap(), [""; 0]);
}

/// A row without a version in its name is known by the whole name.
#[tokio::test]
async fn a_row_without_a_version_is_known_by_its_name() {
    for db in dbs("own_mg_import_named").await {
        let one = || Migrations::new().add(1, "by_hand", F(|_| {}));
        Migrator::new(&db, one()).up().await.unwrap();
        seaorm(&db, &["by_hand"]).await;
        Migrator::new(&db, one()).check_imported().await.unwrap();
        run(&db, "UPDATE seaql_migrations SET version = 'another'").await;
        Migrator::new(&db, one())
            .check_imported()
            .await
            .unwrap_err();
    }
}
