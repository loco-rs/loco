//! `database_configurations_test.rb` (D2931): `configs_for`, `find_db_config` and the hidden configurations, on
//! `DatabaseConfigs`. The current environment (`RAILS_ENV`) is passed as a value.
use loco_orm::database_url::{ConfigsFor, DatabaseConfigs, DatabaseUrl};
use loco_orm_conformance::prelude::*;

fn db(database: &str) -> DatabaseUrl {
    DatabaseUrl {
        database: Some(database.to_owned()),
        ..DatabaseUrl::default()
    }
}

/// The test suite's configuration: `arunit` and `arunit2`, each with a `primary`.
fn arunit() -> DatabaseConfigs {
    DatabaseConfigs::new()
        .named("arunit", "primary", db("activerecord_unittest"))
        .named("arunit2", "primary", db("activerecord_unittest2"))
}

#[tokio::test]
async fn database_configurations__test_empty_returns_true_when_db_configs_are_empty() {
    let _cx = Cx::new(&[]).await;
    let configs = DatabaseConfigs::new();
    check("L13", &configs.is_empty());
    check("L14", &configs.is_empty());
}

#[tokio::test]
async fn database_configurations__test_configs_for_getter_with_env_name() {
    let _cx = Cx::new(&[]).await;
    let configs = arunit().configs_for(ConfigsFor {
        env_name: Some("arunit"),
        ..ConfigsFor::default()
    });
    check("L23", &configs.len());
    check(
        "L24",
        &configs
            .iter()
            .map(|c| c.env_name.clone())
            .collect::<Vec<_>>(),
    );
}

#[tokio::test]
async fn database_configurations__test_configs_for_getter_with_name() {
    let _cx = Cx::new(&[]).await;
    let found = arunit().configs_for(ConfigsFor {
        name: Some("primary"),
        current_env: Some("arunit2"),
        ..ConfigsFor::default()
    });
    check("L32", &found[0].env_name);
    check("L33", &found[0].name);
}

#[tokio::test]
async fn database_configurations__test_configs_for_with_name_symbol() {
    let _cx = Cx::new(&[]).await;
    // `name: :primary` and `"primary"` are the same name here: names are strings.
    let found = arunit().configs_for(ConfigsFor {
        name: Some("primary"),
        current_env: Some("arunit2"),
        ..ConfigsFor::default()
    });
    check("L43", &found[0].env_name);
    check("L44", &found[0].name);
}

#[tokio::test]
async fn database_configurations__test_configs_for_getter_with_env_and_name() {
    let _cx = Cx::new(&[]).await;
    let found = arunit().configs_for(ConfigsFor {
        env_name: Some("arunit"),
        name: Some("primary"),
        ..ConfigsFor::default()
    });
    check("L52", &found[0].env_name);
    check("L53", &found[0].name);
}

#[tokio::test]
async fn database_configurations__test_find_db_config_returns_first_config_for_env() {
    let _cx = Cx::new(&[]).await;
    let configs = DatabaseConfigs::new()
        .named("test", "config_1", db("db"))
        .named("test", "config_2", db("db"))
        .named("test", "config_3", db("db"));
    check("L74", &configs.find_db_config("test", "test").unwrap().name);
}

#[tokio::test]
async fn database_configurations__test_find_db_config_returns_a_db_config_object_for_the_given_env()
{
    let _cx = Cx::new(&[]).await;
    let config = arunit().find_db_config("arunit2", "arunit").unwrap();
    check("L80", &config.env_name);
    check("L81", &config.name);
}

#[tokio::test]
async fn database_configurations__test_find_db_config_prioritize_db_config_object_for_the_current_env(
) {
    let _cx = Cx::new(&[]).await;
    // A top-level `primary` (an environment named `primary`) and the current environment's `primary`.
    let configs = DatabaseConfigs::new()
        .named("primary", "primary", DatabaseUrl::default())
        .named("default_env", "primary", db(":memory:"));
    let config = configs.find_db_config("primary", "default_env").unwrap();
    check("L97", &config.name);
    check("L98", &config.env_name);
    check("L99", &config.database());
}

#[tokio::test]
async fn database_configurations__test_configs_for_with_include_hidden() {
    let _cx = Cx::new(&[]).await;
    let configs = DatabaseConfigs::new()
        .named_hidden(
            "default_env",
            "readonly",
            db("test/db/readonly.sqlite3"),
            true,
            true,
        )
        .named_hidden(
            "default_env",
            "hidden",
            db("test/db/hidden.sqlite3"),
            false,
            false,
        )
        .named("default_env", "default", db("test/db/primary.sqlite3"));
    let query = |include_hidden| ConfigsFor {
        env_name: Some("default_env"),
        include_hidden,
        ..ConfigsFor::default()
    };
    check("L183", &configs.configs_for(query(false)).len());
    check("L184", &configs.configs_for(query(true)).len());
}

// Rows that were `na(R14)` (unit XN, D3304): `register_db_config_handler` with a custom config class.
use loco_orm::database_url::CustomConfig;
use serde_json::json;

/// `CustomHashConfig`: a configuration with a `custom_config` hash, `sharded?` reading it.
struct CustomHashConfig {
    sharded: bool,
}

/// The handler of both rows: a configuration with a `custom_config` key is a `CustomHashConfig`.
fn custom_handler(config: &loco_orm::database_url::EnvConfig) -> Option<CustomConfig> {
    let custom = config.extra.iter().find(|(k, _)| k == "custom_config")?;
    let sharded = custom.1.get("sharded").is_some_and(|v| v != &json!(false));
    Some(CustomConfig::new(CustomHashConfig { sharded }))
}

fn sharded() -> Vec<(String, serde_json::Value)> {
    vec![("custom_config".to_owned(), json!({ "sharded": 1 }))]
}

#[tokio::test]
async fn database_configurations__test_registering_a_custom_config_object() {
    let _cx = Cx::new(&[]).await;
    let configs = DatabaseConfigs::new()
        .register_handler(custom_handler)
        .named_with("test", "config_1", db("db"), false, sharded())
        .named_with("test", "config_2", db("db"), false, Vec::new())
        .configurations();
    let (custom, plain) = (&configs[0], &configs[1]);
    check(
        "L140",
        &custom
            .custom
            .as_ref()
            .and_then(|c| c.get::<CustomHashConfig>())
            .is_some(),
    );
    check("L141", &plain.custom.is_none());
    check(
        "L143",
        &custom
            .custom
            .as_ref()
            .and_then(|c| c.get::<CustomHashConfig>())
            .map(|c| c.sharded),
    );
}

#[tokio::test]
async fn database_configurations__test_configs_for_with_custom_key() {
    let _cx = Cx::new(&[]).await;
    let configs = DatabaseConfigs::new()
        .register_handler(custom_handler)
        .named_with("default_env", "primary", db("primary"), false, sharded())
        .named_with("default_env", "replica", db("hidden"), true, sharded())
        .named_with(
            "default_env",
            "secondary",
            db("secondary"),
            false,
            Vec::new(),
        );
    let count = |config_key, include_hidden| {
        configs
            .configs_for(ConfigsFor {
                env_name: Some("default_env"),
                config_key,
                include_hidden,
                ..ConfigsFor::default()
            })
            .len()
    };
    check("L165", &count(Some("custom_config"), false));
    check("L166", &count(Some("custom_config"), true));
    check("L167", &count(None, false));
}
