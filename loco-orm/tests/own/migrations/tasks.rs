//! What the tasks that destroy a database look at first, and which databases they take.
use std::path::Path;

use loco_orm::migrate::reflect::Reflect;
use loco_orm::migrate::{DatabaseTasks, DbConfig, EnvConfigs, Migrations, Migrator};
use loco_orm::{Db, Error};

use super::common::pg_server_url;
use super::run;
use super::support::File;

/// A database file in `dir`, made for `environment`.
async fn made_for(dir: &Path, name: &str, environment: &str) -> DbConfig {
    let config = DbConfig::named(name, &format!("sqlite://{}/{name}.db", dir.display()));
    make(&config, environment).await;
    config
}

async fn make(config: &DbConfig, environment: &str) {
    let path = config.sqlite_path().unwrap();
    let db = Db::connect(&format!("sqlite://{}?mode=rwc", path.display()))
        .await
        .unwrap();
    let migrations = Migrations::new().add(1, "one", super::F(|_| {}));
    let migrator = Migrator::new(&db, migrations).environment(environment);
    migrator.up().await.unwrap();
    db.close().await;
}

fn there(config: &DbConfig) -> bool {
    config.sqlite_path().unwrap().exists()
}

/// Rails `check_protected_environments!` reads every database of the environment, before any of them goes.
#[tokio::test]
async fn every_database_of_the_environment_is_checked_before_one_goes() {
    let dir = File::new("tasks_every");
    let tasks = DatabaseTasks::new("db");
    let first = made_for(&dir.0, "primary", "development").await;
    let second = made_for(&dir.0, "secondary", "production").await;
    let configs = EnvConfigs::new().env("development", vec![first.clone(), second.clone()]);
    let refused = tasks
        .check_protected_databases(&configs, "development")
        .await
        .unwrap_err();
    assert!(
        matches!(&refused, Error::ProtectedEnvironment { environment } if environment == "production"),
        "{refused:?}"
    );
    tasks
        .drop_current_checked(&configs, "development", true)
        .await
        .unwrap_err();
    tasks
        .purge_current_checked(&configs, "development", true)
        .await
        .unwrap_err();
    tasks
        .truncate_current_checked(&configs, "development")
        .await
        .unwrap_err();
    assert!(there(&first) && there(&second));

    make(&second, "development").await;
    let report = tasks
        .drop_current_checked(&configs, "development", true)
        .await
        .unwrap();
    assert_eq!(report.done, ["primary", "secondary"]);
    assert!(!there(&first) && !there(&second));
}

/// The databases of other environments that a task takes along are not protected ones either.
#[tokio::test]
async fn a_database_taken_along_is_checked_too() {
    let dir = File::new("tasks_along");
    let tasks = DatabaseTasks::new("db");
    let dev = made_for(&dir.0, "dev", "development").await;
    let test = made_for(&dir.0, "test", "production").await;
    let configs = EnvConfigs::new()
        .env("development", vec![dev.clone()])
        .env("test", vec![test.clone()]);
    for refused in [
        tasks
            .drop_current_checked(&configs, "development", false)
            .await
            .unwrap_err(),
        tasks
            .drop_all_checked(&configs, "development")
            .await
            .unwrap_err(),
        tasks
            .purge_all_checked(&configs, "development")
            .await
            .unwrap_err(),
    ] {
        assert!(
            matches!(refused, Error::ProtectedEnvironment { .. }),
            "{refused:?}"
        );
    }
    assert!(there(&dev) && there(&test));
    make(&test, "test").await;
    let report = tasks
        .drop_all_checked(&configs, "development")
        .await
        .unwrap();
    assert_eq!(report.done, ["dev", "test"]);
    assert!(!there(&dev) && !there(&test));
}

/// A file named relative to `root` is looked for there.
#[tokio::test]
async fn a_relative_file_is_checked_under_the_root() {
    let dir = File::new("tasks_root");
    let config = DbConfig::primary("sqlite://under_root.db").root(&dir.0);
    make(&config, "production").await;
    let tasks = DatabaseTasks::new("db");
    for refused in [
        tasks.drop_checked(&config, "development").await,
        tasks.purge_checked(&config, "development").await,
    ] {
        assert!(
            matches!(refused, Err(Error::ProtectedEnvironment { .. })),
            "{refused:?}"
        );
    }
    let configs = EnvConfigs::new().env("development", vec![config.clone()]);
    let emptied = DatabaseTasks::truncate_current(&configs, "development").await;
    assert_eq!(emptied.unwrap(), [("primary".to_owned(), vec![])]);
    assert!(there(&config));
    assert!(!Path::new("under_root.db").exists());
}

/// `sqlite:file` names the file `file`, and `sqlite::memory:` none.
#[test]
fn the_file_of_a_sqlite_url() {
    let path = |url: &str| DbConfig::primary(url).sqlite_path();
    assert_eq!(path("sqlite:a.db").as_deref(), Some(Path::new("a.db")));
    assert_eq!(
        path("sqlite://dir/a.db?mode=rwc").as_deref(),
        Some(Path::new("dir/a.db"))
    );
    assert_eq!(path("sqlite::memory:"), None);
    assert_eq!(path("sqlite://:memory:"), None);
}

/// Only the `_all` tasks leave a database on another host alone.
#[tokio::test]
async fn the_current_databases_are_taken_wherever_they_are() {
    // Nothing answers there, so a task that tries it fails.
    let elsewhere = |name: &str| {
        DbConfig::named(
            name,
            "postgres://orm:orm@127.0.0.2:1/loco_own_elsewhere?connect_timeout=1",
        )
    };
    let configs = EnvConfigs::new().env("production", vec![elsewhere("primary")]);
    DatabaseTasks::create_current(&configs, "production", false)
        .await
        .unwrap_err();
    DatabaseTasks::drop_current(&configs, "production", false)
        .await
        .unwrap_err();
    DatabaseTasks::purge_current(&configs, "production", false)
        .await
        .unwrap_err();
    let left = DatabaseTasks::drop_all(&[elsewhere("primary")])
        .await
        .unwrap();
    assert!(left.done.is_empty());
    assert_eq!(
        left.warnings,
        ["This task only modifies local databases. loco_own_elsewhere is on a remote host."]
    );
}

/// A host in the query of a URL is the host the driver connects to.
#[tokio::test]
async fn a_host_in_the_query_is_looked_at() {
    let local = |url: &str| DbConfig::primary(url).is_local();
    assert!(!local("postgres:///app?host=db.example.com"));
    assert!(!local("postgres://localhost/app?hostaddr=10.0.0.7"));
    assert!(!local(
        "postgres://localhost/app?sslmode=disable&host=db.example.com"
    ));
    assert!(local("postgres:///app?host=/var/run/postgresql"));
    assert!(local("postgres://db.example.com/app?host=localhost"));
    assert!(local("postgres:///app"));
}

/// Rails says that a database is already there and goes on to the next.
#[tokio::test]
async fn creating_goes_on_past_a_database_that_is_there() {
    let dir = File::new("tasks_there");
    let dev = made_for(&dir.0, "dev", "development").await;
    let test = DbConfig::named("test", &format!("sqlite://{}/test.db", dir.0.display()));
    let configs = EnvConfigs::new()
        .env("development", vec![dev.clone()])
        .env("test", vec![test.clone()]);
    let report = DatabaseTasks::create_current(&configs, "development", false)
        .await
        .unwrap();
    assert_eq!(report.done, ["test"]);
    assert_eq!(
        report.warnings,
        [format!("Database '{}' already exists", dev.database())]
    );
    assert!(there(&test));
    // The one that was there is as it was.
    let refused = DatabaseTasks::new("db").protected_environments(&["development"]);
    refused.drop_checked(&dev, "development").await.unwrap_err();
}

/// The check leaves no connection behind: PostgreSQL drops no database that somebody is connected to.
#[tokio::test]
async fn a_checked_database_can_be_dropped() {
    let Ok(server) = pg_server_url() else {
        return;
    };
    let (base, query) = server
        .split_once('?')
        .map_or((server.as_str(), ""), |(b, q)| (b, q));
    let head = &base[..base.rfind('/').unwrap()];
    // A `/` in the query is not the one before the name.
    let url = format!("{head}/loco%5Fown_checked?application_name=a/b&{query}");
    let config = DbConfig::primary(url.trim_end_matches('&'));
    assert_eq!(config.database(), "loco_own_checked");
    DatabaseTasks::drop(&config).await.unwrap();
    DatabaseTasks::create(&config).await.unwrap();
    let db = Db::connect(url.trim_end_matches('&')).await.unwrap();
    let migrations = Migrations::new().add(1, "one", super::F(|_| {}));
    let migrator = Migrator::new(&db, migrations).environment("test");
    migrator.up().await.unwrap();
    run(&db, "CREATE TABLE kept (id integer)").await;
    db.close().await;
    let tasks = DatabaseTasks::new("db");
    for _ in 0..3 {
        tasks
            .drop_checked(&config, "development")
            .await
            .unwrap_err();
    }
    tasks.drop_checked(&config, "test").await.unwrap();
    assert!(Db::connect(url.trim_end_matches('&')).await.is_err());
}

/// A file that cannot be removed is not reported as dropped.
#[tokio::test]
async fn a_file_that_stays_is_an_error() {
    let dir = File::new("tasks_stays");
    // A directory in its place: `remove_file` refuses it for every user.
    std::fs::create_dir(dir.0.join("a.db")).unwrap();
    let config = DbConfig::primary(&dir.url());
    DatabaseTasks::drop(&config).await.unwrap_err();
}

/// Rails `establish_connection(environment)` after `db:create`: here the caller asks for it.
#[tokio::test]
async fn a_configuration_opens_its_database() {
    let dir = File::new("tasks_opens");
    let config = DbConfig::primary("sqlite://opened.db")
        .root(&dir.0)
        .ledger_table("ledger");
    let configs = EnvConfigs::new().env("test", vec![config]);
    DatabaseTasks::create_current(&configs, "test", false)
        .await
        .unwrap();
    let db = configs.connect("test").await.unwrap();
    assert_eq!(db.ledger_table_name(), "ledger");
    run(&db, "CREATE TABLE here (id integer)").await;
    db.close().await;
    assert!(dir.0.join("opened.db").metadata().unwrap().len() > 0);
    let missing = configs.connect("staging").await.err().unwrap();
    assert!(matches!(missing, Error::Configuration(_)), "{missing:?}");
}

/// SQLite and the operating system say `File exists` and `unable to open database file`: the error
/// names the file, whoever finds out.
#[tokio::test]
async fn a_database_file_that_cannot_be_used_is_named() {
    let dir = std::env::temp_dir().join(format!("loco-orm-file-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("folder/inner")).unwrap();
    std::fs::write(dir.join("text"), "not a database ".repeat(100)).unwrap();
    for name in ["text/app.sqlite", "text/new/app.sqlite", "folder", "text"] {
        let path = dir.join(name).display().to_string();
        let url = format!("sqlite://{path}?mode=rwc");
        let named = |error: Error| match error {
            Error::DatabaseFile {
                path: named,
                message,
            } => {
                assert_eq!(named, path);
                assert!(!message.is_empty());
            }
            other => panic!("{name}: {other:?}"),
        };
        named(match Db::connect(&url).await {
            Err(error) => error,
            Ok(db) => loco_orm::raw::execute("CREATE TABLE t (id INTEGER)")
                .run()
                .on(&db)
                .await
                .unwrap_err(),
        });
        if name.contains('/') {
            named(Db::create_database(&url, None).await.unwrap_err());
        }
        if name == "folder" {
            named(Db::drop_database(&url).await.unwrap_err());
        }
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// `structure_dump`, `structure_load` and `charset_current` with no task registered.
#[tokio::test]
async fn the_built_in_tasks_dump_and_load_a_structure() {
    let dir = File::new("tasks_structure");
    let dir = dir.0.as_path();
    let from = made_for(dir, "from", "test").await;
    let to_url = format!("sqlite://{}/to.db", dir.display());
    let to = DbConfig::named("to", &to_url);
    DatabaseTasks::create(&to).await.unwrap();

    let tasks = DatabaseTasks::new(dir);
    let file = dir.join("structure.sql");
    let file = file.to_str().unwrap();
    tasks.structure_dump(&from, file, None).await.unwrap();
    tasks.structure_load(&to, file, None).await.unwrap();

    let configs = EnvConfigs::new().env("test", vec![from, to]);
    let db = configs.connect("test").await.unwrap();
    let tables = db.schema().tables().await.unwrap();
    db.close().await;
    assert!(tables.iter().any(|t| t == "schema_migrations"));
    let db = Db::connect(&to_url).await.unwrap();
    assert_eq!(db.schema().tables().await.unwrap(), tables);
    db.close().await;

    let charset = tasks.charset_current(&configs, "test", Some("to")).await;
    assert_eq!(charset.unwrap(), "UTF-8");
    let missing = tasks
        .collation_current(&configs, "test", Some("other"))
        .await;
    let message = missing.unwrap_err().to_string();
    assert!(message.contains("`test` environment has no database called `other`"));
}
