use loco::{
    settings,
    wizard::{AssetsOption, BackgroundOption, DBOption, Selections},
    OS,
};
use rstest::rstest;

use super::*;
use crate::assertion;

fn run_settings(db: DBOption) -> settings::Settings {
    settings::Settings {
        package_name: "loco-app-test".to_string(),
        module_name: "loco_app_test".to_string(),
        db: db.into(),
        ..Default::default()
    }
}

pub fn run_generator(db: DBOption) -> TestGenerator {
    TestGenerator::generate(run_settings(db))
}

#[rstest]
fn test_config_file_no_db(
    #[values("config/development.yaml", "config/test.yaml")] config_file: &str,
) {
    let generator = run_generator(DBOption::None);
    let content = assertion::yaml::load(generator.path(config_file));
    assertion::yaml::assert_path_is_empty(&content, &["database"]);
}

#[rstest]
fn test_config_with_sqlite(
    #[values(DBOption::Sqlite, DBOption::Postgres)] db: DBOption,
    #[values("config/development.yaml", "config/test.yaml")] config_file: &str,
) {
    let generator = run_generator(db.clone());
    let content = assertion::yaml::load(generator.path(config_file));

    insta::assert_snapshot!(
        format!(
            "{}_config_database_{:?}",
            config_file.replace(['/', '.'], "_"),
            db
        ),
        format!(
            "{:#?}",
            assertion::yaml::get_value_at_path(&content, &["database"]).unwrap()
        )
    );
}

/// With another setting in development, tests pass and the page fails there.
#[rstest]
fn development_and_test_agree_on_strict_loading(
    #[values(DBOption::Sqlite, DBOption::Postgres)] db: DBOption,
) {
    let generator = run_generator(db);
    let strict = |env: &str| {
        let content = assertion::yaml::load(generator.path(&format!("config/{env}.yaml")));
        content["database"]
            .get("strict_loading_by_default")
            .cloned()
    };
    assert_eq!(strict("development"), strict("test"));
}

/// `PostgreSQL` checks the password of every new connection with thousands of
/// rounds of SHA-256, and a test opens several connections.
#[test]
fn development_builds_optimize_the_password_hash_of_a_connection() {
    let generator = run_generator(DBOption::Postgres);
    let content = assertion::toml::load(generator.path("Cargo.toml"));
    for package in ["sqlx-postgres", "sha2"] {
        let level = content["profile"]["dev"]["package"]
            .get(package)
            .and_then(|package| package["opt-level"].as_integer());
        assert_eq!(level, Some(3), "{package}");
    }
}

#[rstest]
fn test_cargo_toml(#[values(DBOption::None, DBOption::Sqlite, DBOption::Postgres)] db: DBOption) {
    let generator = run_generator(db.clone());
    let content = assertion::toml::load(generator.path("Cargo.toml"));

    insta::assert_snapshot!(
        format!("cargo_dependencies_{:?}", db),
        content.get("dependencies").unwrap()
    );
}

#[rstest]
fn test_app_rs(#[values(DBOption::None, DBOption::Sqlite, DBOption::Postgres)] db: DBOption) {
    let generator = run_generator(db.clone());
    insta::assert_snapshot!(
        format!("src_app_rs_{:?}", db),
        std::fs::read_to_string(generator.path("src/app.rs")).expect("could not open file")
    );
}

#[rstest]
fn test_src_lib_rs(#[values(DBOption::None, DBOption::Sqlite, DBOption::Postgres)] db: DBOption) {
    let generator = run_generator(db.clone());

    let content =
        std::fs::read_to_string(generator.path("src/lib.rs")).expect("could not open file");

    if db.enable() {
        assertion::string::assert_line_regex(&content, "(?m)^pub mod models;$");
    } else {
        assertion::string::assert_str_not_exists(&content, "pub mod models;");
    }
}

#[rstest]
fn test_src_bin_main_rs(
    #[values(DBOption::None, DBOption::Sqlite, DBOption::Postgres)] db: DBOption,
) {
    let generator = run_generator(db.clone());

    let content =
        std::fs::read_to_string(generator.path("src/bin/main.rs")).expect("could not open file");

    // loco-orm apps have no migrator crate, with or without a database.
    assertion::string::assert_str_not_exists(&content, "(?m)^use migration::Migrator;$");
    assertion::string::assert_line_regex(&content, r"(?m)^    app::main\(\).await$");
}

/// The app a Windows machine is given; it is generated the same everywhere.
#[rstest]
fn test_src_bin_tool_rs(
    #[values(DBOption::None, DBOption::Sqlite, DBOption::Postgres)] db: DBOption,
) {
    let generator = TestGenerator::generate(settings::Settings {
        os: OS::Windows,
        ..run_settings(db)
    });

    let content =
        std::fs::read_to_string(generator.path("src/bin/tool.rs")).expect("could not open file");

    // loco-orm apps have no migrator crate, with or without a database.
    assertion::string::assert_str_not_exists(&content, "(?m)^use migration::Migrator;$");
    assertion::string::assert_line_regex(&content, r"(?m)^    app::main\(\).await$");
}

#[rstest]
fn test_tests_mod_rs(#[values(DBOption::None, DBOption::Sqlite, DBOption::Postgres)] db: DBOption) {
    let generator = run_generator(db.clone());

    let content =
        std::fs::read_to_string(generator.path("tests/mod.rs")).expect("could not open file");

    if db.enable() {
        assertion::string::assert_line_regex(&content, "(?m)^mod models;$");
    } else {
        assertion::string::assert_str_not_exists(&content, "mod models;");
    }
}

fn from_wizard(db: DBOption, background: BackgroundOption) -> settings::Settings {
    settings::Settings::from_wizard(
        "loco-app-test",
        &Selections {
            db,
            background,
            asset: AssetsOption::None,
        },
        OS::Linux,
    )
}

fn strings_at(content: &toml::Value, path: &[&str]) -> Vec<String> {
    assertion::toml::get_value_at_path(content, path)
        .and_then(toml::Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|v| v.as_str().map(ToString::to_string))
                .collect()
        })
        .unwrap_or_default()
}

/// A Postgres app must not compile SQLite: no `sqlite` feature, and default
/// features off.
#[test]
fn postgres_app_does_not_compile_sqlite() {
    let generator =
        TestGenerator::generate(from_wizard(DBOption::Postgres, BackgroundOption::Async));
    let content = assertion::toml::load(generator.path("Cargo.toml"));

    assertion::toml::eq_path_value_eq_bool(
        &content,
        &["workspace", "dependencies", "loco-rs", "default-features"],
        false,
    );
    let loco = strings_at(&content, &["dependencies", "loco-rs", "features"]);
    assert!(!loco.iter().any(|f| f == "sqlite"), "{loco:?}");
    assert!(loco.iter().any(|f| f == "postgres"), "{loco:?}");
    assert!(!content["dependencies"]
        .as_table()
        .unwrap()
        .contains_key("sea-orm"));
}

/// A SQLite app must not compile Postgres: no `postgres` feature, and default
/// features off.
#[test]
fn sqlite_app_does_not_compile_postgres() {
    let generator = TestGenerator::generate(from_wizard(DBOption::Sqlite, BackgroundOption::Async));
    let content = assertion::toml::load(generator.path("Cargo.toml"));

    assertion::toml::eq_path_value_eq_bool(
        &content,
        &["workspace", "dependencies", "loco-rs", "default-features"],
        false,
    );
    let loco = strings_at(&content, &["dependencies", "loco-rs", "features"]);
    assert!(!loco.iter().any(|f| f == "postgres"), "{loco:?}");
    assert!(loco.iter().any(|f| f == "sqlite"), "{loco:?}");
    assert!(!content["dependencies"]
        .as_table()
        .unwrap()
        .contains_key("sea-orm"));
}

/// A SQLite app with a Postgres queue still needs the Postgres driver.
#[test]
fn sqlite_app_with_postgres_queue_enables_the_postgres_driver() {
    let settings = from_wizard(DBOption::Sqlite, BackgroundOption::QueuePostgres);
    let names = &settings.features.names;
    assert!(names.iter().any(|n| n == "postgres"), "{names:?}");
}

/// `Features::defaults_without` lists the framework's default features by
/// hand, so it has to change whenever `[features] default` in loco-rs does.
#[test]
fn feature_list_matches_loco_defaults() {
    let manifest = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../Cargo.toml");
    let content: toml::Value = toml::from_str(&std::fs::read_to_string(manifest).unwrap()).unwrap();
    let mut defaults = strings_at(&content, &["features", "default"]);
    defaults.sort();

    let mut ours: Vec<String> = settings::LOCO_DEFAULT_FEATURES
        .iter()
        .map(ToString::to_string)
        .collect();
    ours.sort();
    assert_eq!(ours, defaults);
}

#[test]
fn postgres_queue_does_not_list_postgres_twice() {
    let settings = from_wizard(DBOption::Postgres, BackgroundOption::QueuePostgres);
    let n = settings
        .features
        .names
        .iter()
        .filter(|n| *n == "postgres")
        .count();
    assert_eq!(n, 1, "{:?}", settings.features.names);
}

/// A Postgres pool of one connection stalls any code that holds a transaction
/// (or an advisory lock) while another query or a job needs a connection: the
/// second acquire waits `connect_timeout` and fails, in development and test
/// only. SQLite keeps one, since it has a single writer.
#[rstest]
fn postgres_dev_and_test_pools_have_more_than_one_connection(
    #[values("config/development.yaml", "config/test.yaml")] config_file: &str,
) {
    let max = |db: DBOption| {
        let generator = run_generator(db);
        let content = assertion::yaml::load(generator.path(config_file));
        assertion::yaml::get_value_at_path(&content, &["database", "max_connections"])
            .and_then(serde_yaml::Value::as_str)
            .unwrap()
            .to_string()
    };
    assert_eq!(
        max(DBOption::Postgres),
        r#"<%= get_env(name="DB_MAX_CONNECTIONS", default=get_env(name="RAILS_MAX_THREADS", default="5")) %>"#
    );
    assert_eq!(
        max(DBOption::Sqlite),
        r#"<%= get_env(name="DB_MAX_CONNECTIONS", default=get_env(name="RAILS_MAX_THREADS", default="1")) %>"#
    );
}

/// `cargo loco start` makes the file of a `SQLite` app, but no database on a `PostgreSQL` server.
#[rstest]
#[case(
    DBOption::Postgres,
    "```sh\ncargo loco db prepare   # creates the database and its tables\ncargo loco start\n```"
)]
#[case(DBOption::Sqlite, "```sh\ncargo loco start\n```")]
#[case(DBOption::None, "```sh\ncargo loco start\n```")]
fn the_quick_start_has_every_step(#[case] db: DBOption, #[case] steps: &str) {
    let generator = run_generator(db);
    let readme = std::fs::read_to_string(generator.path("README.md")).expect("a README");
    let start = readme.split("## Quick Start\n\n").nth(1).expect("a start");
    assert!(start.starts_with(steps), "{start}");
}

/// The queue of an app without a database of its own needs one on a `PostgreSQL` server too.
#[test]
fn the_quick_start_creates_the_database_of_the_queue() {
    let generator = TestGenerator::generate(settings::Settings::from_wizard(
        "test-app",
        &Selections {
            db: DBOption::None,
            background: BackgroundOption::QueuePostgres,
            asset: AssetsOption::None,
        },
        OS::Linux,
    ));
    let readme = std::fs::read_to_string(generator.path("README.md")).expect("a README");
    assert!(
        readme.contains(
            "cargo loco db prepare   # creates the database of the queue\ncargo loco start\n"
        ),
        "{readme}"
    );
}
