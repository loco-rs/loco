//! `na(R14)` audit (D2134): the rows loco-orm has an equivalent for. `connection_handler_test.rb:66`,
//! `hash_config_test.rb:278` and `:287`, `encryption/config_test.rb:10`.
use loco_orm::crypto::ErrorKind;
use loco_orm::{ConnectOptions, Db, EncryptionConfig, Encryptor};
use loco_orm_conformance::oracle::{check_holds, rails_skipped};
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn connection_adapters__connection_handler__test_validates_db_configuration_and_raises_on_invalid_adapter(
) {
    let _cx = Cx::new(&[]).await;
    // `establish_connection` of a configuration whose adapter is "ridiculous": the scheme names no adapter.
    check_err(
        "L73",
        &Db::connect("ridiculous://localhost/app").await.map(|_| ()),
    );
}

#[tokio::test]
async fn database_configurations__hash_config__test_validate_checks_the_adapter_exists() {
    let _cx = Cx::new(&[]).await;
    // `HashConfig.new("default_env", "primary", adapter: ..).validate!`
    let adapters = AdapterRegistry::default();
    let config = |adapter: &str| {
        loco_orm::database_url::DatabaseConfigs::new()
            .named_url(
                "default_env",
                "primary",
                &format!("{adapter}://localhost/app"),
            )
            .unwrap()
            .configurations()
            .remove(0)
    };
    check("L280", &config("abstract").validate(&adapters).is_ok());
    check_err("L282", &config("potato").validate(&adapters));
    // A URL to connect to that names it is refused as well.
    check_err(
        "L282#0",
        &loco_orm::database_url::DatabaseUrl::parse("potato://localhost/app").map(|_| ()),
    );
}

#[tokio::test]
async fn database_configurations__hash_config__test_inspect_does_not_show_secrets() {
    let _cx = Cx::new(&[]).await;
    // `HashConfig.new("default_env", "primary", { adapter: "abstract", password: "hunter2" }).inspect`
    let config = loco_orm::database_url::DatabaseConfigs::new()
        .named_url("default_env", "primary", "abstract://:hunter2@/")
        .unwrap()
        .configurations()
        .remove(0);
    let shown = config.inspect(&AdapterRegistry::default()).unwrap();
    // The two class names, as Rails has them.
    let shown = shown
        .replace(
            "#<EnvConfig ",
            "#<ActiveRecord::DatabaseConfigurations::HashConfig ",
        )
        .replace(
            "=AbstractAdapter>",
            "=ActiveRecord::ConnectionAdapters::AbstractAdapter>",
        );
    // The configuration has the password, and neither it nor its `{:?}` shows it.
    let given = config.url.password.as_deref() == Some("hunter2");
    let hidden = given && !format!("{config:?}").contains("hunter2");
    check("L289", &hidden.then_some(shown));
}

#[tokio::test]
async fn encryption__config__test_required_keys_will_raise_a_config_error_when_accessed_but_not_set(
) {
    let _cx = Cx::new(&[]).await;
    let cfg = |primary: &str| -> EncryptionConfig {
        serde_json::from_value(serde_json::json!({
            "primary_key": primary, "deterministic_key": "d", "key_derivation_salt": "s"
        }))
        .unwrap()
    };
    // `@config.primary_key = nil` then `@config.primary_key` raises `Errors::Configuration`.
    let unset = Encryptor::new(&cfg(""))
        .err()
        .map(|e| e.kind() == ErrorKind::Configuration);
    check_raised(
        "L12",
        "ActiveRecord::Encryption::Errors::Configuration",
        unset.and_then(|is_configuration| is_configuration.then_some("configuration")),
    );
    check_held(
        "L17",
        &["assert_nothing_raised"],
        Encryptor::new(&cfg("some key")).is_ok(),
    );
}

#[tokio::test]
async fn database_configurations__hash_config__test_default_schema_dump_value() {
    let _cx = Cx::new(&[]).await;
    let config = loco_orm::migrate::DbConfig::primary("sqlite::memory:");
    check("L217", &crate::hash_config::schema_dump(&config));
}

// ---- registration_test.rb (unit XN, D3304): `ConnectionAdapters.register` / `resolve`. -----------
use loco_orm::database_url::AdapterRegistry;
use loco_orm_conformance::oracle::check_match;

/// The three rows share one body: `resolve("fake")` fails before the adapter is registered, with the
/// message Rails gives, and answers its class after. (Rails' string and symbol keys are one `&str`.)
fn resolve_fake(keys: [&str; 3]) {
    let mut registry = AdapterRegistry::default();
    let missing: loco_orm::Result<String> = registry.resolve("fake").map(str::to_owned);
    check_err(keys[0], &missing);
    let message = missing.err().map(|e| e.to_string()).unwrap_or_default();
    check_match(
        keys[1],
        &message,
        "Database configuration specifies nonexistent 'fake' adapter. Available adapters are:",
    );
    registry.register("fake", "FakeActiveRecordAdapter");
    check(keys[2], &registry.resolve("fake").map(str::to_owned));
}

#[tokio::test]
async fn connection_adapters__registration__test_register_registers_a_new_database_adapter_and_resolve_can_find_it_and_raises_if_it_cannot(
) {
    let _cx = Cx::new(&[]).await;
    resolve_fake(["L19", "L23", "L30"]);
}

#[tokio::test]
async fn connection_adapters__registration__test_register_allows_for_symbol_key() {
    let _cx = Cx::new(&[]).await;
    resolve_fake(["L34", "L38", "L45"]);
}

#[tokio::test]
async fn connection_adapters__registration__test_resolve_allows_for_symbol_key() {
    let _cx = Cx::new(&[]).await;
    resolve_fake(["L49", "L53", "L60"]);
}

#[tokio::test]
async fn connection_adapters__registration__test_resolve_raises_if_the_adapter_is_using_the_pre_7_2_adapter_registration_api(
) {
    let _cx = Cx::new(&[]).await;
    // `fake` is registered (the support adapter loaded before this test); `fake_legacy`, which used the
    // pre-7.2 registration API, is not, so it is a name nothing answers to.
    let mut registry = AdapterRegistry::default();
    registry.register("fake", "FakeActiveRecordAdapter");
    let result: loco_orm::Result<String> = registry.resolve("fake_legacy").map(str::to_owned);
    check_err("L72", &result);
    let message = match result {
        Err(loco_orm::Error::Configuration(message)) => message,
        _ => String::new(),
    };
    check("L76", &message);
}
