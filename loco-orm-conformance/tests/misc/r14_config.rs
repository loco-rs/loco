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
    // `HashConfig.new(adapter: "abstract").validate!` is true for an adapter that exists; here a SQLite URL.
    check(
        "L280",
        &loco_orm::database_url::DatabaseUrl::parse("sqlite::memory:").is_ok(),
    );
    check_err(
        "L282",
        &loco_orm::database_url::DatabaseUrl::parse("potato://localhost/app").map(|_| ()),
    );
}

#[tokio::test]
async fn database_configurations__hash_config__test_inspect_does_not_show_secrets() {
    let _cx = Cx::new(&[]).await;
    let options = ConnectOptions::new("postgres://user:hunter2@localhost/app");
    let shown = format!("{options:?}");
    check_held("L289", &["assert_equal"], !shown.contains("hunter2"));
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
    // `HashConfig.new(.., adapter: "abstract").schema_dump` is `schema.rb`; loco-orm's default is
    // the dump file `schema.rs` (`SchemaFile::Default`), not a name written in the config.
    let config = loco_orm::migrate::DbConfig::from_url("primary", "postgres://localhost/foo");
    check_held(
        "L217",
        &["assert_equal"],
        config.schema_dump == loco_orm::migrate::SchemaFile::Default,
    );
}
