use loco::{
    settings,
    wizard::{self, AssetsOption, BackgroundOption, DBOption},
    OS,
};
use rstest::rstest;

use super::*;
use crate::assertion;

#[test]
fn test_queue_sqlite_without_db_includes_db_sqlite_feature() {
    let settings = settings::Settings::from_wizard(
        "test-app",
        &wizard::Selections {
            db: DBOption::None,
            background: BackgroundOption::QueueSqlite,
            asset: AssetsOption::None,
        },
        OS::Linux,
    );
    let generator = TestGenerator::generate(settings);
    let content = assertion::toml::load(generator.path("Cargo.toml"));

    assertion::toml::eq_path_value_eq_bool(
        &content,
        &["workspace", "dependencies", "loco-rs", "default-features"],
        false,
    );
    assertion::toml::assert_path_value_eq_array(
        &content,
        &["dependencies", "loco-rs", "features"],
        &[
            toml::Value::String("cli".into()),
            toml::Value::String("generators".into()),
            toml::Value::String("compression".into()),
            toml::Value::String("cache_inmem".into()),
            toml::Value::String("worker".into()),
            toml::Value::String("db-sqlite".into()),
            toml::Value::String("macros".into()),
        ],
    );
}

// `db-postgres` is its own feature now, so a db-less app with a Postgres queue
// has to ask for it or `queue.kind: Postgres` fails to parse at boot.
#[test]
fn test_queue_postgres_without_db_includes_db_postgres_feature() {
    let settings = settings::Settings::from_wizard(
        "test-app",
        &wizard::Selections {
            db: DBOption::None,
            background: BackgroundOption::QueuePostgres,
            asset: AssetsOption::None,
        },
        OS::Linux,
    );
    let generator = TestGenerator::generate(settings);
    let content = assertion::toml::load(generator.path("Cargo.toml"));

    assertion::toml::eq_path_value_eq_bool(
        &content,
        &["workspace", "dependencies", "loco-rs", "default-features"],
        false,
    );
    assertion::toml::assert_path_value_eq_array(
        &content,
        &["dependencies", "loco-rs", "features"],
        &[
            toml::Value::String("cli".into()),
            toml::Value::String("generators".into()),
            toml::Value::String("compression".into()),
            toml::Value::String("cache_inmem".into()),
            toml::Value::String("worker".into()),
            toml::Value::String("db-postgres".into()),
            toml::Value::String("macros".into()),
        ],
    );
}

pub fn run_generator(background: BackgroundOption) -> TestGenerator {
    let settings = settings::Settings {
        background: background.into(),
        ..Default::default()
    };

    TestGenerator::generate(settings)
}

#[rstest]
fn test_config_file_queue(
    #[values("config/development.yaml", "config/test.yaml")] config_file: &str,
    #[values(
        BackgroundOption::Async,
        BackgroundOption::QueueRedis,
        BackgroundOption::QueuePostgres,
        BackgroundOption::QueueSqlite,
        BackgroundOption::Blocking
    )]
    background: BackgroundOption,
) {
    let generator = run_generator(background.clone());
    let content = assertion::yaml::load(generator.path(config_file));

    match background {
        BackgroundOption::QueueRedis
        | BackgroundOption::QueuePostgres
        | BackgroundOption::QueueSqlite => {
            assertion::yaml::assert_path_is_object(&content, &["queue"]);
            assertion::yaml::assert_path_key_count(&content, &["queue"], 3);
        }
        BackgroundOption::Async | BackgroundOption::Blocking => {
            assertion::yaml::assert_path_is_empty(&content, &["queue"]);
        }
    }
}

#[rstest]
fn test_config_file_workers(
    #[values("config/development.yaml")] config_file: &str,
    #[values(
        BackgroundOption::Async,
        BackgroundOption::QueueRedis,
        BackgroundOption::QueuePostgres,
        BackgroundOption::QueueSqlite,
        BackgroundOption::Blocking
    )]
    background: BackgroundOption,
) {
    let generator = run_generator(background.clone());
    let content = assertion::yaml::load(generator.path(config_file));

    match background {
        BackgroundOption::Async => {
            assertion::yaml::assert_path_value_eq_string(
                &content,
                &["workers", "mode"],
                "BackgroundAsync",
            );
        }
        BackgroundOption::QueueRedis
        | BackgroundOption::QueuePostgres
        | BackgroundOption::QueueSqlite => {
            assertion::yaml::assert_path_value_eq_string(
                &content,
                &["workers", "mode"],
                "BackgroundQueue",
            );
        }
        BackgroundOption::Blocking => {
            assertion::yaml::assert_path_value_eq_string(
                &content,
                &["workers", "mode"],
                "ForegroundBlocking",
            );
        }
    };

    assertion::yaml::assert_path_key_count(&content, &["workers"], 1);
}

#[rstest]
fn test_config_file_workers_tests(
    #[values(
        BackgroundOption::Async,
        BackgroundOption::QueueRedis,
        BackgroundOption::QueuePostgres,
        BackgroundOption::QueueSqlite,
        BackgroundOption::Blocking
    )]
    background: BackgroundOption,
) {
    let generator = run_generator(background.clone());
    let content = assertion::yaml::load(generator.path("config/test.yaml"));

    match background {
        BackgroundOption::Async => {
            assertion::yaml::assert_path_value_eq_string(
                &content,
                &["workers", "mode"],
                "ForegroundBlocking",
            );
        }
        BackgroundOption::QueueRedis
        | BackgroundOption::QueuePostgres
        | BackgroundOption::QueueSqlite => {
            assertion::yaml::assert_path_value_eq_string(
                &content,
                &["workers", "mode"],
                "ForegroundBlocking",
            );
        }
        BackgroundOption::Blocking => {
            assertion::yaml::assert_path_value_eq_string(
                &content,
                &["workers", "mode"],
                "ForegroundBlocking",
            );
        }
    };

    assertion::yaml::assert_path_key_count(&content, &["workers"], 1);
}

#[rstest]
fn test_app_rs(
    #[values(
        BackgroundOption::Async,
        BackgroundOption::QueueRedis,
        BackgroundOption::QueuePostgres,
        BackgroundOption::QueueSqlite,
        BackgroundOption::Blocking
    )]
    background: BackgroundOption,
) {
    let generator = run_generator(background.clone());
    insta::assert_snapshot!(
        format!("src_app_rs_{:?}", background),
        std::fs::read_to_string(generator.path("src/app.rs")).expect("could not open file")
    );
}

#[rstest]
fn test_src_lib_rs(
    #[values(
        BackgroundOption::Async,
        BackgroundOption::QueueRedis,
        BackgroundOption::QueuePostgres,
        BackgroundOption::QueueSqlite,
        BackgroundOption::Blocking
    )]
    background: BackgroundOption,
) {
    let generator = run_generator(background.clone());

    let content =
        std::fs::read_to_string(generator.path("src/lib.rs")).expect("could not open file");

    assertion::string::assert_line_regex(&content, "(?m)^pub mod workers;$");
}

#[rstest]
fn test_tests_mod_rs(
    #[values(
        BackgroundOption::Async,
        BackgroundOption::QueueRedis,
        BackgroundOption::QueuePostgres,
        BackgroundOption::QueueSqlite,
        BackgroundOption::Blocking
    )]
    background: BackgroundOption,
) {
    let generator = run_generator(background.clone());

    let content =
        std::fs::read_to_string(generator.path("tests/mod.rs")).expect("could not open file");

    assertion::string::assert_line_regex(&content, "(?m)^mod workers;$");
}

/// The Postgres queue shares `DATABASE_URL` with the database, so its default
/// must name the same database: `<app>_development` / `<app>_test`, not a
/// hardcoded `loco_development` that a fresh app never creates.
#[rstest]
fn postgres_queue_uri_defaults_to_the_apps_database(
    #[values(("config/development.yaml", "development"), ("config/test.yaml", "test"))]
    (config_file, env): (&str, &str),
    #[values(DBOption::Postgres, DBOption::Sqlite, DBOption::None)] db: DBOption,
) {
    let settings = settings::Settings::from_wizard(
        "test-app",
        &wizard::Selections {
            db: db.clone(),
            background: BackgroundOption::QueuePostgres,
            asset: AssetsOption::None,
        },
        OS::Linux,
    );
    let generator = TestGenerator::generate(settings);
    let content = assertion::yaml::load(generator.path(config_file));

    let queue_uri = assertion::yaml::get_value_at_path(&content, &["queue", "uri"])
        .and_then(serde_yaml::Value::as_str)
        .expect("queue.uri");
    let expected = format!("postgres://loco:loco@localhost:5432/test-app_{env}");
    assert!(
        queue_uri.contains(&format!("default=\"{expected}\"")),
        "queue.uri default should be {expected}: {queue_uri}"
    );

    if db == DBOption::Postgres {
        let db_uri = assertion::yaml::get_value_at_path(&content, &["database", "uri"])
            .and_then(serde_yaml::Value::as_str)
            .expect("database.uri");
        assert_eq!(queue_uri, db_uri);
    }
}
