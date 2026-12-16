//! The `database-tasks` rows (unit ST, D1408): Rails `sqlite_rake_test`, `postgresql_rake_test`,
//! `postgresql/active_schema_test` and `postgresql_adapter_test` (`database_exists?`). Those
//! files have no recorded oracle trace, so each Rails test maps to a behaviour here (see the
//! table in guide §304). SQLite always; PostgreSQL when `ORM_PG_URL` is set.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

#[allow(dead_code)]
#[path = "../w4_support/scratch.rs"]
mod scratch;
use loco_orm::migrate::{DatabaseTasks, DbConfig};
use loco_orm::{structure, CreateDatabase, Db};

fn scratch(tag: &str) -> scratch::Scratch {
    let dir = scratch::path(format!("st_rows_{tag}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn sqlite_config(file: &str, root: &std::path::Path) -> DbConfig {
    DbConfig::primary(&format!("sqlite://{file}")).root(root)
}

// ---- active_schema_test (the SQL text) --------------------------------------------------

#[test]
fn create_database_sql_matches_rails() {
    // test_create_database_with_encoding
    assert_eq!(
        CreateDatabase::new().sql("matt"),
        r#"CREATE DATABASE "matt" ENCODING = 'utf8'"#
    );
    assert_eq!(
        CreateDatabase::new().encoding("latin1").sql("aimonetti"),
        r#"CREATE DATABASE "aimonetti" ENCODING = 'latin1'"#
    );
    // test_create_database_with_collation_and_ctype
    assert_eq!(
        CreateDatabase::new()
            .encoding("UTF8")
            .collation("ja_JP.UTF8")
            .ctype("ja_JP.UTF8")
            .sql("aimonetti"),
        r#"CREATE DATABASE "aimonetti" ENCODING = 'UTF8' LC_COLLATE = 'ja_JP.UTF8' LC_CTYPE = 'ja_JP.UTF8'"#
    );
    // test_create_database_with_locale_provider_and_locale
    assert_eq!(
        CreateDatabase::new()
            .locale_provider(loco_orm::LocaleProvider::Builtin)
            .locale("C.UTF-8")
            .sql("aimonetti"),
        r#"CREATE DATABASE "aimonetti" ENCODING = 'utf8' LOCALE_PROVIDER = 'builtin' LOCALE = 'C.UTF-8'"#
    );
    // owner, template, tablespace are identifiers; a quote in a value is doubled.
    assert_eq!(
        CreateDatabase::new()
            .owner("me")
            .template("template0")
            .tablespace("fast")
            .connection_limit(5)
            .collation("it's")
            .sql("a\"b"),
        r#"CREATE DATABASE "a""b" ENCODING = 'utf8' OWNER = "me" TEMPLATE = "template0" LC_COLLATE = 'it''s' TABLESPACE = "fast" CONNECTION LIMIT = 5"#
    );
}

// ---- sqlite_rake_test -------------------------------------------------------------------

#[tokio::test]
async fn sqlite_create_reports_like_rails() {
    let root = scratch("create");
    let config = sqlite_config("db_create.sqlite3", &root);
    let file = root.join("db_create.sqlite3");

    // test_db_checks_database_exists / test_db_create_establishes_a_connection:
    // nothing there yet, and creating it leaves a file that opens.
    assert!(!file.exists());
    // test_when_db_created_successfully_outputs_info_to_stdout
    let made = DatabaseTasks::create_reported(&config).await.unwrap();
    assert_eq!(made.to_string(), "Created database 'db_create.sqlite3'");
    assert!(!made.is_error());
    assert!(file.exists());
    let db = Db::connect(&format!("sqlite://{}", file.display()))
        .await
        .unwrap();
    db.close().await;

    // test_db_create_when_file_exists (stderr) and test_db_create_with_file_does_nothing:
    // the file is left exactly as it was.
    std::fs::write(&file, b"keep").ok();
    let again = DatabaseTasks::create_reported(&config).await.unwrap();
    assert_eq!(
        again.to_string(),
        "Database 'db_create.sqlite3' already exists"
    );
    assert!(again.is_error());
    assert_eq!(std::fs::read(&file).unwrap(), b"keep");

    // test_db_create_with_error_prints_message: a directory in the way of the file.
    let blocked = sqlite_config("sub/db.sqlite3", &root);
    std::fs::write(root.join("sub"), b"a file, not a directory").unwrap();
    let err = DatabaseTasks::create_reported(&blocked).await.unwrap_err();
    assert_eq!(
        err.to_string(),
        "configuration: Couldn't create 'sub/db.sqlite3' database. Please check your configuration."
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[tokio::test]
async fn sqlite_drop_resolves_the_path_and_reports() {
    let root = scratch("drop");
    let file = root.join("db_create.sqlite3");

    // test_checks_db_dir_is_absolute / test_generates_absolute_path_with_given_root
    let relative = sqlite_config("db_create.sqlite3", &root);
    assert_eq!(relative.sqlite_path().as_deref(), Some(file.as_path()));
    // test_removes_file_with_absolute_path: the absolute spelling is used as written.
    let absolute = DbConfig::primary(&format!("sqlite://{}", file.display())).root("/elsewhere");
    assert_eq!(absolute.sqlite_path().as_deref(), Some(file.as_path()));
    // No root: the path stays as written; in-memory has none.
    assert_eq!(
        DbConfig::primary("sqlite://a.sqlite3")
            .sqlite_path()
            .as_deref(),
        Some(std::path::Path::new("a.sqlite3"))
    );
    assert_eq!(DbConfig::primary("sqlite://:memory:").sqlite_path(), None);

    for config in [relative, absolute] {
        // The file, and its -shm / -wal files, go.
        for suffix in ["", "-shm", "-wal"] {
            std::fs::write(format!("{}{suffix}", file.display()), b"x").unwrap();
        }
        // test_when_db_dropped_successfully_outputs_info_to_stdout
        let dropped = DatabaseTasks::drop_reported(&config).await.unwrap();
        // The name is the database as configured: relative as written, absolute in full.
        assert_eq!(
            dropped.to_string(),
            format!("Dropped database '{}'", config.database())
        );
        for suffix in ["", "-shm", "-wal"] {
            assert!(!std::path::Path::new(&format!("{}{suffix}", file.display())).exists());
        }
        // Dropping what is not there is an error, not a message.
        assert!(DatabaseTasks::drop_reported(&config).await.is_err());
    }
    let _ = std::fs::remove_dir_all(&root);
}

#[tokio::test]
async fn sqlite_charset_and_collation() {
    // test_db_retrieves_charset: the connection's encoding; test_db_retrieves_collation:
    // SQLite has no database-wide collation to ask for.
    let db = Db::connect("sqlite::memory:").await.unwrap();
    assert_eq!(db.charset().await.unwrap(), "UTF-8");
    assert_eq!(db.collation().await.unwrap(), None);
}

// ---- postgresql_rake_test / postgresql_adapter_test -------------------------------------

fn pg_base() -> Option<String> {
    let base = std::env::var("ORM_PG_URL").ok()?;
    Some(base.trim_end_matches('/').to_owned())
}

#[tokio::test]
async fn postgres_create_options_reach_the_database() {
    let Some(base) = pg_base() else {
        eprintln!("skip postgres: ORM_PG_URL not set");
        return;
    };
    // test_creates_database_with_default_encoding
    let url = format!("{base}_st_rows_enc");
    let _ = Db::drop_database(&url).await;
    assert!(Db::create_database_with(&url, &CreateDatabase::new())
        .await
        .unwrap());
    let db = Db::connect(&url).await.unwrap();
    assert_eq!(db.charset().await.unwrap(), "UTF8");
    db.close().await;
    assert!(Db::drop_database(&url).await.unwrap());

    // test_creates_database_with_given_encoding (latin1 needs template0 and a C locale)
    assert!(Db::create_database_with(
        &url,
        &CreateDatabase::new()
            .encoding("latin1")
            .template("template0")
            .collation("C")
            .ctype("C")
    )
    .await
    .unwrap());
    let db = Db::connect(&url).await.unwrap();
    assert_eq!(db.charset().await.unwrap(), "LATIN1");
    db.close().await;
    assert!(Db::drop_database(&url).await.unwrap());

    // test_creates_database_with_given_collation_and_ctype, and the locale provider
    assert!(Db::create_database_with(
        &url,
        &CreateDatabase::new()
            .template("template0")
            .locale_provider(loco_orm::LocaleProvider::Libc)
            .locale("C")
    )
    .await
    .unwrap());
    let db = Db::connect(&url).await.unwrap();
    assert_eq!(db.collation().await.unwrap().as_deref(), Some("C"));
    db.close().await;
    assert!(Db::drop_database(&url).await.unwrap());
}

#[tokio::test]
async fn postgres_create_and_drop_report_like_rails() {
    let Some(base) = pg_base() else {
        eprintln!("skip postgres: ORM_PG_URL not set");
        return;
    };
    let url = format!("{base}_st_rows_msg");
    let name = url
        .rsplit('/')
        .next()
        .unwrap()
        .split('?')
        .next()
        .unwrap()
        .to_string();
    let _ = Db::drop_database(&url).await;
    let config = DbConfig::primary(&url);
    // postgresql_adapter_test: database_exists? false, then true.
    assert!(!Db::database_exists(&url).await.unwrap());
    // test_when_database_created_successfully_outputs_info_to_stdout
    let made = DatabaseTasks::create_reported(&config).await.unwrap();
    assert_eq!(made.to_string(), format!("Created database '{name}'"));
    assert!(Db::database_exists(&url).await.unwrap());
    // test_create_when_database_exists_outputs_info_to_stderr
    let again = DatabaseTasks::create_reported(&config).await.unwrap();
    assert_eq!(
        again.to_string(),
        format!("Database '{name}' already exists")
    );
    assert!(again.is_error());
    // test_when_database_dropped_successfully_outputs_info_to_stdout
    let dropped = DatabaseTasks::drop_reported(&config).await.unwrap();
    assert_eq!(dropped.to_string(), format!("Dropped database '{name}'"));
    assert!(!Db::database_exists(&url).await.unwrap());

    // test_db_create_with_error_prints_message: no server on that port.
    let nowhere = DbConfig::primary("postgres://orm:orm@127.0.0.1:1/never");
    let err = DatabaseTasks::create_reported(&nowhere).await.unwrap_err();
    assert_eq!(
        err.to_string(),
        "configuration: Couldn't create 'never' database. Please check your configuration."
    );
}

#[tokio::test]
async fn postgres_purge_clears_active_connections() {
    let Some(base) = pg_base() else {
        eprintln!("skip postgres: ORM_PG_URL not set");
        return;
    };
    let url = format!("{base}_st_rows_purge");
    let _ = Db::drop_database(&url).await;
    Db::create_database(&url, None).await.unwrap();
    for via_tasks in [false, true] {
        // The app still holds a pool on the database it purges.
        let held = Db::connect(&url).await.unwrap();
        raw_marker(&held).await;
        if via_tasks {
            DatabaseTasks::purge(&DbConfig::primary(&url))
                .await
                .unwrap();
        } else {
            // test_drops_database, test_creates_database, test_clears_active_connections
            assert!(structure::purge(&url).await.unwrap());
        }
        // A fresh, empty database is there.
        let fresh = Db::connect(&url).await.unwrap();
        let rows: Vec<(String,)> =
            loco_orm::raw::query("SELECT tablename FROM pg_tables WHERE schemaname = 'public'")
                .all(&fresh)
                .await
                .unwrap();
        assert!(rows.is_empty(), "{rows:?}");
        fresh.close().await;
        held.close().await;
    }
    assert!(Db::drop_database(&url).await.unwrap());
}

async fn raw_marker(db: &Db) {
    loco_orm::raw::execute("CREATE TABLE marker (id integer)")
        .run(db)
        .await
        .unwrap();
}
