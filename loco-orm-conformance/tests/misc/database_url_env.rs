//! `connection_adapters/merge_and_resolve_default_url_config_test.rb`, the rows that were `na(R14)` for the
//! environment they read (`ENV["DATABASE_URL"]`, `RAILS_ENV`, `RACK_ENV`; D2135). The environment is a value
//! here: the URL a test put in `DATABASE_URL` is the `url` argument of `resolve`, and the environment it resolved
//! is the name the test asked for (`default_env` when `RAILS_ENV` and `RACK_ENV` are unset). Each config of a
//! tiered Rails config is its own name; a config's own `DATABASE_URL` (`PRIMARY_DATABASE_URL`) is its `url`.
use loco_orm::database_url::{Adapters, DatabaseConfigs, DatabaseUrl};
use loco_orm::Dialect;
use loco_orm_conformance::prelude::*;
use serde_json::{json, Map, Value};

fn rails_hash(adapter: &str, u: &DatabaseUrl) -> Value {
    let mut m = Map::new();
    m.insert(":adapter".into(), json!(adapter));
    if let Some(url) = &u.verbatim {
        m.insert(":url".into(), json!(url));
        return Value::Object(m);
    }
    for (key, value) in [
        (":host", &u.host),
        (":user", &u.user),
        (":password", &u.password),
        (":database", &u.database),
    ] {
        if let Some(v) = value {
            m.insert(key.into(), json!(v));
        }
    }
    if let Some(port) = u.port {
        m.insert(":port".into(), json!(port));
    }
    for (k, v) in &u.params {
        m.insert(format!(":{k}"), json!(v));
    }
    Value::Object(m)
}

/// The adapter Rails names for a URL's scheme (`postgres` is `postgresql`).
fn adapter_of(url: &str) -> &str {
    match url.split_once(':').map_or(url, |(s, _)| s) {
        "postgres" => "postgresql",
        other => other,
    }
}

fn config(dialect: Dialect, database: &str) -> DatabaseUrl {
    DatabaseUrl {
        dialect: Some(dialect),
        database: Some(database.into()),
        ..DatabaseUrl::default()
    }
}

const PG: &str = "postgres://localhost/foo";

fn pg_hash(u: &DatabaseUrl) -> Value {
    rails_hash("postgresql", u)
}

#[tokio::test]
async fn connection_adapters__merge_and_resolve_default_url_config__test_invalid_string_config() {
    let _cx = Cx::new(&[]).await;
    check_err(
        "L37",
        &DatabaseConfigs::new().env_url("foo", "bar").map(|_| ()),
    );
}

#[tokio::test]
async fn connection_adapters__merge_and_resolve_default_url_config__test_invalid_symbol_config() {
    let _cx = Cx::new(&[]).await;
    // `{ "foo" => :bar }`: a symbol is not a URL either.
    check_err(
        "L45",
        &DatabaseConfigs::new().env_url("foo", "bar").map(|_| ()),
    );
}

#[tokio::test]
async fn connection_adapters__merge_and_resolve_default_url_config__test_resolver_with_database_uri_and_current_env_symbol_key(
) {
    let _cx = Cx::new(&[]).await;
    let c = DatabaseConfigs::new().env("not_production", config(Dialect::Postgres, "not_foo"));
    check(
        "L56",
        &pg_hash(&c.resolve("default_env", Some(PG)).unwrap()),
    );
}

#[tokio::test]
async fn connection_adapters__merge_and_resolve_default_url_config__test_resolver_with_database_uri_and_current_env_symbol_key_and_rails_env(
) {
    let _cx = Cx::new(&[]).await;
    let c = DatabaseConfigs::new().env("not_production", config(Dialect::Postgres, "not_foo"));
    check("L67", &pg_hash(&c.resolve("foo", Some(PG)).unwrap()));
}

#[tokio::test]
async fn connection_adapters__merge_and_resolve_default_url_config__test_resolver_with_database_uri_and_current_env_symbol_key_and_rack_env(
) {
    let _cx = Cx::new(&[]).await;
    let c = DatabaseConfigs::new().env("not_production", config(Dialect::Postgres, "not_foo"));
    check("L87", &pg_hash(&c.resolve("foo", Some(PG)).unwrap()));
}

#[tokio::test]
async fn connection_adapters__merge_and_resolve_default_url_config__test_resolver_with_nil_database_url_and_current_env(
) {
    let _cx = Cx::new(&[]).await;
    let c = DatabaseConfigs::new().env(
        "foo",
        DatabaseUrl {
            dialect: Some(Dialect::Postgres),
            ..DatabaseUrl::default()
        },
    );
    check(
        "L76",
        &rails_hash("postgresql", &c.resolve("foo", None).unwrap()),
    );
}

#[tokio::test]
async fn connection_adapters__merge_and_resolve_default_url_config__test_resolver_with_database_uri_and_known_key(
) {
    let _cx = Cx::new(&[]).await;
    // `url:` of a `production` entry that names no scheme: the entry keeps its own settings where the URL
    // is not applied (the adapter is `abstract` there, so the URL's postgres host and name do not replace them).
    let base = DatabaseUrl {
        host: Some("localhost".into()),
        ..config(Dialect::Postgres, "not_foo")
    };
    let c = DatabaseConfigs::new().env("production", base);
    let got = c.resolve("production", None).unwrap();
    check("L96", &rails_hash("abstract", &got));
}

#[tokio::test]
async fn connection_adapters__merge_and_resolve_default_url_config__test_resolver_with_database_uri_and_multiple_envs(
) {
    let _cx = Cx::new(&[]).await;
    let c = DatabaseConfigs::new()
        .env("production", config(Dialect::Postgres, "foo_prod"))
        .env("test", config(Dialect::Postgres, "foo_test"));
    let got = c.resolve("test", Some("postgres://localhost")).unwrap();
    check("L107", &pg_hash(&got));
}

#[tokio::test]
async fn connection_adapters__merge_and_resolve_default_url_config__test_environment_does_not_exist_in_config_url_does_exist(
) {
    let _cx = Cx::new(&[]).await;
    let c = DatabaseConfigs::new().env("not_default_env", config(Dialect::Postgres, "not_foo"));
    check(
        "L166",
        &pg_hash(&c.resolve("default_env", Some(PG)).unwrap()),
    );
}

#[tokio::test]
async fn connection_adapters__merge_and_resolve_default_url_config__test_string_connection() {
    let _cx = Cx::new(&[]).await;
    let c = DatabaseConfigs::new().env_url("default_env", PG).unwrap();
    check("L188", &pg_hash(&c.resolve("default_env", None).unwrap()));
}

#[tokio::test]
async fn connection_adapters__merge_and_resolve_default_url_config__test_hash() {
    let _cx = Cx::new(&[]).await;
    let c = DatabaseConfigs::new().env("production", config(Dialect::Postgres, "foo"));
    check(
        "L220",
        &rails_hash("postgresql", &c.resolve("production", None).unwrap()),
    );
}

#[tokio::test]
async fn connection_adapters__merge_and_resolve_default_url_config__test_blank() {
    let _cx = Cx::new(&[]).await;
    check(
        "L226",
        &DatabaseConfigs::new()
            .resolve("default_env", None)
            .ok()
            .map(|u| u.database),
    );
}

#[tokio::test]
async fn connection_adapters__merge_and_resolve_default_url_config__test_blank_with_database_url() {
    let _cx = Cx::new(&[]).await;
    check(
        "L240",
        &pg_hash(
            &DatabaseConfigs::new()
                .resolve("default_env", Some(PG))
                .unwrap(),
        ),
    );
}

#[tokio::test]
async fn connection_adapters__merge_and_resolve_default_url_config__test_blank_with_database_url_with_rails_env(
) {
    let _cx = Cx::new(&[]).await;
    check(
        "L255",
        &pg_hash(
            &DatabaseConfigs::new()
                .resolve("default_env", Some(PG))
                .unwrap(),
        ),
    );
}

#[tokio::test]
async fn connection_adapters__merge_and_resolve_default_url_config__test_blank_with_database_url_with_rack_env(
) {
    let _cx = Cx::new(&[]).await;
    check(
        "L270",
        &pg_hash(
            &DatabaseConfigs::new()
                .resolve("default_env", Some(PG))
                .unwrap(),
        ),
    );
}

#[tokio::test]
async fn connection_adapters__merge_and_resolve_default_url_config__test_merge_no_conflicts_with_database_url(
) {
    let _cx = Cx::new(&[]).await;
    let base = DatabaseUrl {
        dialect: Some(Dialect::Postgres),
        params: vec![("max_connections".into(), "5".into())],
        ..DatabaseUrl::default()
    };
    let c = DatabaseConfigs::new().env("default_env", base);
    let got = c.resolve("default_env", Some(PG)).unwrap();
    check("L335", &pg_hash(&got));
}

#[tokio::test]
async fn connection_adapters__merge_and_resolve_default_url_config__test_merge_conflicts_with_database_url(
) {
    let _cx = Cx::new(&[]).await;
    let base = DatabaseUrl {
        dialect: Some(Dialect::Postgres),
        params: vec![("max_connections".into(), "5".into())],
        ..DatabaseUrl::default()
    };
    let c = DatabaseConfigs::new().env(
        "default_env",
        DatabaseUrl {
            database: Some("NOT-FOO".into()),
            ..base
        },
    );
    let got = c.resolve("default_env", Some(PG)).unwrap();
    check("L350", &pg_hash(&got));
}

#[tokio::test]
async fn connection_adapters__merge_and_resolve_default_url_config__test_merge_no_conflicts_with_database_url_and_adapter(
) {
    let _cx = Cx::new(&[]).await;
    let base = DatabaseUrl {
        dialect: Some(Dialect::Postgres),
        params: vec![("max_connections".into(), "5".into())],
        ..DatabaseUrl::default()
    };
    let c = DatabaseConfigs::new().env("default_env", base);
    let got = c.resolve("default_env", Some(PG)).unwrap();
    check("L365", &pg_hash(&got));
}

#[tokio::test]
async fn connection_adapters__merge_and_resolve_default_url_config__test_merge_no_conflicts_with_database_url_and_numeric_max_connections(
) {
    let _cx = Cx::new(&[]).await;
    let base = DatabaseUrl {
        dialect: Some(Dialect::Postgres),
        params: vec![("max_connections".into(), "5".into())],
        ..DatabaseUrl::default()
    };
    let c = DatabaseConfigs::new().env("default_env", base);
    let got = c.resolve("default_env", Some(PG)).unwrap();
    let mut shown = pg_hash(&got);
    shown[":max_connections"] = json!(got.param_as::<i64>("max_connections").unwrap());
    check("L380", &shown);
}

#[tokio::test]
async fn connection_adapters__merge_and_resolve_default_url_config__test_tiered_configs_with_database_url(
) {
    let _cx = Cx::new(&[]).await;
    // `default_env` holds two configs, `primary` and `animals`; `DATABASE_URL` is laid over the primary one only.
    let base = |_: &str| DatabaseUrl {
        dialect: Some(Dialect::Postgres),
        params: vec![("max_connections".into(), "5".into())],
        ..DatabaseUrl::default()
    };
    let c = DatabaseConfigs::new()
        .env("primary", base("primary"))
        .env("animals", base("animals"));
    let mut primary = pg_hash(&c.resolve("primary", Some(PG)).unwrap());
    primary[":max_connections"] = json!(5);
    check("L402", &primary);
    let mut animals = rails_hash("abstract", &c.resolve("animals", None).unwrap());
    animals[":max_connections"] = json!(5);
    check("L408", &animals);
}

#[tokio::test]
async fn connection_adapters__merge_and_resolve_default_url_config__test_separate_database_env_vars(
) {
    let _cx = Cx::new(&[]).await;
    // `PRIMARY_DATABASE_URL` and `ANIMALS_DATABASE_URL` are each config's own URL, over `DATABASE_URL`.
    let c = DatabaseConfigs::new()
        .env(
            "primary",
            DatabaseUrl {
                dialect: Some(Dialect::Postgres),
                ..DatabaseUrl::default()
            },
        )
        .env(
            "animals",
            DatabaseUrl {
                dialect: Some(Dialect::Postgres),
                ..DatabaseUrl::default()
            },
        );
    check(
        "L425",
        &c.resolve("primary", Some("postgres://localhost/primary"))
            .unwrap()
            .database,
    );
    check(
        "L429",
        &c.resolve("animals", Some("postgres://localhost/animals"))
            .unwrap()
            .database,
    );
}

#[tokio::test]
async fn connection_adapters__merge_and_resolve_default_url_config__test_does_not_change_other_environments(
) {
    let _cx = Cx::new(&[]).await;
    let production = DatabaseUrl {
        host: Some("localhost".into()),
        ..config(Dialect::Postgres, "not_foo")
    };
    let c = DatabaseConfigs::new().env("production", production).env(
        "default_env",
        DatabaseUrl {
            dialect: Some(Dialect::Postgres),
            ..DatabaseUrl::default()
        },
    );
    check(
        "L440",
        &rails_hash("abstract", &c.resolve("production", None).unwrap()),
    );
    check(
        "L444",
        &pg_hash(&c.resolve("default_env", Some(PG)).unwrap()),
    );
}

#[tokio::test]
async fn connection_adapters__merge_and_resolve_default_url_config__test_protocol_adapter_mapping_is_used_and_can_be_updated(
) {
    let _cx = Cx::new(&[]).await;
    let adapters = Adapters::new().alias("potato", Dialect::Postgres);
    let got = DatabaseUrl::parse_with("potato://localhost/exampledb", &adapters).unwrap();
    check("L479", &rails_hash("postgresql", &got));
}

#[tokio::test]
async fn connection_adapters__merge_and_resolve_default_url_config__test_protocol_adapter_mapping_translates_underscores_to_dashes(
) {
    let _cx = Cx::new(&[]).await;
    // `protocol_adapters.custom_protocol = "postgresql"` answers the URL scheme `custom-protocol`.
    let adapters = Adapters::new().alias("custom_protocol", Dialect::Postgres);
    let got = DatabaseUrl::parse_with("custom-protocol://localhost/exampledb", &adapters).unwrap();
    check("L490", &rails_hash("postgresql", &got));
}

#[tokio::test]
async fn connection_adapters__merge_and_resolve_default_url_config__test_protocol_adapter_mapping_handles_sqlite3_file_urls(
) {
    let _cx = Cx::new(&[]).await;
    let adapters = Adapters::new().alias("custom-protocol", Dialect::Sqlite);
    let got = DatabaseUrl::parse_with("custom-protocol:/path/to/db.sqlite3", &adapters).unwrap();
    check("L501", &rails_hash("sqlite3", &got));
}

#[tokio::test]
async fn connection_adapters__merge_and_resolve_default_url_config__test_resolver_with_database_uri_and_unknown_symbol_key(
) {
    let _cx = Cx::new(&[]).await;
    // `DATABASE_URL` is set, but the environment asked for (`production`) has no entry and the URL is for another
    // environment: Rails cannot tell which adapter `production` is (`AdapterNotSpecified`); here the environment
    // is not configured.
    let c = DatabaseConfigs::new().env("not_production", config(Dialect::Postgres, "not_foo"));
    check_err("L113", &c.resolve("production", None).map(|_| ()));
}

// Rows that were `na(R14)` (unit XN, D3304): the adapter a scheme names, an adapter this crate does not have included.
#[tokio::test]
async fn connection_adapters__merge_and_resolve_default_url_config__test_protocol_adapter_mapping_is_used(
) {
    let _cx = Cx::new(&[]).await;
    let got = DatabaseUrl::parse_any("mysql://localhost/exampledb", &Adapters::new()).unwrap();
    check("L458", &rails_hash(got.adapter.as_deref().unwrap(), &got));
}

#[tokio::test]
async fn connection_adapters__merge_and_resolve_default_url_config__test_protocol_adapter_mapping_falls_through_if_non_found(
) {
    let _cx = Cx::new(&[]).await;
    let got = DatabaseUrl::parse_any("unknown://localhost/exampledb", &Adapters::new()).unwrap();
    check("L468", &rails_hash(got.adapter.as_deref().unwrap(), &got));
}
