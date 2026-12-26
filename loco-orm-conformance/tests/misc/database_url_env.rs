//! `connection_adapters/merge_and_resolve_default_url_config_test.rb`, the rows that read the environment
//! (`ENV["DATABASE_URL"]`, `RAILS_ENV`, `RACK_ENV`; D2135). The environment is a value here: [`Env`] holds what a test put in
//! `ENV`, `DatabaseConfigs::default_env` names the current environment, and `DatabaseConfigs::resolve_all` lays the URL
//! over it alone.
use loco_orm::database_url::{Adapters, ConfigsFor, DatabaseConfigs, DatabaseUrl};
use loco_orm::Dialect;
use loco_orm_conformance::oracle::{known_gap, Dialect as OracleDialect};
use loco_orm_conformance::prelude::*;
use serde_json::{json, Map, Value};

/// `configuration_hash`: the settings under Rails' symbol keys. The adapter is the dialect the settings resolved to; a name
/// loco-orm has no dialect for (`abstract`) stays in `adapter`.
pub fn rails_hash(u: &DatabaseUrl) -> Value {
    let mut m = Map::new();
    let adapter = match u.dialect {
        Some(Dialect::Sqlite) => Some("sqlite3"),
        Some(_) => Some("postgresql"),
        None => u.adapter.as_deref(),
    };
    if let Some(adapter) = adapter {
        m.insert(":adapter".into(), json!(adapter));
    }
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

/// What a test put in `ENV`.
#[derive(Clone, Copy, Default)]
pub struct Env {
    pub database_url: Option<&'static str>,
    pub rails_env: Option<&'static str>,
    pub rack_env: Option<&'static str>,
}

impl Env {
    /// `ENV["DATABASE_URL"] = url`.
    pub fn url(url: &'static str) -> Self {
        Self {
            database_url: Some(url),
            ..Self::default()
        }
    }

    /// `DatabaseConfigurations.new(config)` under this environment.
    fn configurations(self, config: &DatabaseConfigs) -> loco_orm::Result<DatabaseConfigs> {
        let current = DatabaseConfigs::default_env(self.rails_env, self.rack_env);
        let resolved = config.resolve_all(&current, self.database_url)?;
        Ok(resolved
            .iter()
            .fold(DatabaseConfigs::new(), |all, (name, url)| {
                all.env(name, url.clone())
            }))
    }

    /// `resolve_config(config, env_name)` (`:28`): the current environment when none is named.
    pub fn resolve_config(self, config: &DatabaseConfigs, env_name: Option<&str>) -> Option<Value> {
        let current = DatabaseConfigs::default_env(self.rails_env, self.rack_env);
        self.configurations(config)
            .unwrap()
            .configs_for(ConfigsFor {
                env_name: Some(env_name.unwrap_or(&current)),
                name: Some("primary"),
                ..ConfigsFor::default()
            })
            .first()
            .map(|c| rails_hash(&c.url))
    }

    /// `resolve_db_config(spec, config).configuration_hash` (`:33`).
    pub fn resolve_db_config(
        self,
        spec: &str,
        config: &DatabaseConfigs,
    ) -> loco_orm::Result<Value> {
        let url = self.configurations(config)?.resolve(spec, None)?;
        Ok(rails_hash(&url))
    }
}

/// `{ "adapter" => "abstract" }`.
pub fn abstract_adapter() -> DatabaseUrl {
    DatabaseUrl {
        adapter: Some("abstract".into()),
        ..DatabaseUrl::default()
    }
}

/// `{ "adapter" => "abstract", "database" => database }`.
pub fn abstract_database(database: &str) -> DatabaseUrl {
    DatabaseUrl {
        database: Some(database.into()),
        ..abstract_adapter()
    }
}

/// `{ "adapter" => "postgresql", "database" => database }`.
fn postgres_database(database: &str) -> DatabaseUrl {
    DatabaseUrl {
        dialect: Some(Dialect::Postgres),
        database: Some(database.into()),
        ..DatabaseUrl::default()
    }
}

/// `base` with `"max_connections" => "5"`.
fn five_connections(base: DatabaseUrl) -> DatabaseUrl {
    DatabaseUrl {
        params: vec![("max_connections".into(), "5".into())],
        ..base
    }
}

/// A URL setting is text; the row that gave the number 5 reads it as one.
fn as_number(mut hash: Value, key: &str) -> Value {
    if let Some(n) = hash[key].as_str().and_then(|t| t.parse::<i64>().ok()) {
        hash[key] = json!(n);
    }
    hash
}

const PG: &str = "postgres://localhost/foo";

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
    let config = DatabaseConfigs::new().env("not_production", abstract_database("not_foo"));
    check(
        "L56",
        &Env::url(PG).resolve_db_config("default_env", &config),
    );
}

#[tokio::test]
async fn connection_adapters__merge_and_resolve_default_url_config__test_resolver_with_database_uri_and_current_env_symbol_key_and_rails_env(
) {
    let _cx = Cx::new(&[]).await;
    let config = DatabaseConfigs::new().env("not_production", abstract_database("not_foo"));
    let env = Env {
        rails_env: Some("foo"),
        ..Env::url(PG)
    };
    check("L67", &env.resolve_db_config("foo", &config));
}

#[tokio::test]
async fn connection_adapters__merge_and_resolve_default_url_config__test_resolver_with_database_uri_and_current_env_symbol_key_and_rack_env(
) {
    let _cx = Cx::new(&[]).await;
    let config = DatabaseConfigs::new().env("not_production", abstract_database("not_foo"));
    let env = Env {
        rack_env: Some("foo"),
        ..Env::url(PG)
    };
    check("L87", &env.resolve_db_config("foo", &config));
}

#[tokio::test]
async fn connection_adapters__merge_and_resolve_default_url_config__test_resolver_with_nil_database_url_and_current_env(
) {
    let _cx = Cx::new(&[]).await;
    // `"url" => ENV["DATABASE_URL"]` is nil: the entry has its adapter alone.
    let config = DatabaseConfigs::new().env(
        "foo",
        DatabaseUrl {
            dialect: Some(Dialect::Postgres),
            ..DatabaseUrl::default()
        },
    );
    let env = Env {
        rails_env: Some("foo"),
        ..Env::default()
    };
    check("L76", &env.resolve_db_config("foo", &config));
}

#[tokio::test]
async fn connection_adapters__merge_and_resolve_default_url_config__test_resolver_with_database_uri_and_known_key(
) {
    let _cx = Cx::new(&[]).await;
    let production = DatabaseUrl {
        host: Some("localhost".into()),
        ..abstract_database("not_foo")
    };
    let config = DatabaseConfigs::new().env("production", production);
    // `DATABASE_URL` is the current environment's (`default_env`), not `production`'s.
    check(
        "L96",
        &Env::url(PG).resolve_db_config("production", &config),
    );
}

#[tokio::test]
async fn connection_adapters__merge_and_resolve_default_url_config__test_resolver_with_database_uri_and_multiple_envs(
) {
    let _cx = Cx::new(&[]).await;
    let config = DatabaseConfigs::new()
        .env("production", postgres_database("foo_prod"))
        .env("test", postgres_database("foo_test"));
    let env = Env {
        rails_env: Some("test"),
        ..Env::url("postgres://localhost")
    };
    check("L107", &env.resolve_db_config("test", &config));
}

#[tokio::test]
async fn connection_adapters__merge_and_resolve_default_url_config__test_environment_does_not_exist_in_config_url_does_exist(
) {
    let _cx = Cx::new(&[]).await;
    let config = DatabaseConfigs::new().env("not_default_env", abstract_database("not_foo"));
    check(
        "L166",
        &Env::url(PG).resolve_config(&config, Some("default_env")),
    );
}

#[tokio::test]
async fn connection_adapters__merge_and_resolve_default_url_config__test_string_connection() {
    let _cx = Cx::new(&[]).await;
    let config = DatabaseConfigs::new().env_url("default_env", PG).unwrap();
    check(
        "L188",
        &Env::default().resolve_config(&config, Some("default_env")),
    );
}

#[tokio::test]
async fn connection_adapters__merge_and_resolve_default_url_config__test_hash() {
    let _cx = Cx::new(&[]).await;
    let config = DatabaseConfigs::new().env("production", postgres_database("foo"));
    check(
        "L220",
        &Env::default().resolve_config(&config, Some("production")),
    );
}

#[tokio::test]
async fn connection_adapters__merge_and_resolve_default_url_config__test_blank() {
    let _cx = Cx::new(&[]).await;
    check(
        "L226",
        &Env::default().resolve_config(&DatabaseConfigs::new(), Some("default_env")),
    );
}

#[tokio::test]
async fn connection_adapters__merge_and_resolve_default_url_config__test_blank_with_database_url() {
    let _cx = Cx::new(&[]).await;
    check(
        "L240",
        &Env::url(PG).resolve_config(&DatabaseConfigs::new(), None),
    );
}

#[tokio::test]
async fn connection_adapters__merge_and_resolve_default_url_config__test_blank_with_database_url_with_rails_env(
) {
    let _cx = Cx::new(&[]).await;
    let env = Env {
        rails_env: Some("not_production"),
        ..Env::url(PG)
    };
    check("L255", &env.resolve_config(&DatabaseConfigs::new(), None));
}

#[tokio::test]
async fn connection_adapters__merge_and_resolve_default_url_config__test_blank_with_database_url_with_rack_env(
) {
    let _cx = Cx::new(&[]).await;
    let env = Env {
        rack_env: Some("not_production"),
        ..Env::url(PG)
    };
    check("L270", &env.resolve_config(&DatabaseConfigs::new(), None));
}

#[tokio::test]
async fn connection_adapters__merge_and_resolve_default_url_config__test_merge_no_conflicts_with_database_url(
) {
    let _cx = Cx::new(&[]).await;
    let config = DatabaseConfigs::new().env("default_env", five_connections(abstract_adapter()));
    check("L335", &Env::url(PG).resolve_config(&config, None));
}

#[tokio::test]
async fn connection_adapters__merge_and_resolve_default_url_config__test_merge_conflicts_with_database_url(
) {
    let _cx = Cx::new(&[]).await;
    let config = DatabaseConfigs::new().env(
        "default_env",
        five_connections(abstract_database("NOT-FOO")),
    );
    check("L350", &Env::url(PG).resolve_config(&config, None));
}

#[tokio::test]
async fn connection_adapters__merge_and_resolve_default_url_config__test_merge_no_conflicts_with_database_url_and_adapter(
) {
    let _cx = Cx::new(&[]).await;
    let base = DatabaseUrl {
        dialect: Some(Dialect::Postgres),
        ..DatabaseUrl::default()
    };
    let config = DatabaseConfigs::new().env("default_env", five_connections(base));
    check("L365", &Env::url(PG).resolve_config(&config, None));
}

#[tokio::test]
async fn connection_adapters__merge_and_resolve_default_url_config__test_merge_no_conflicts_with_database_url_and_numeric_max_connections(
) {
    let _cx = Cx::new(&[]).await;
    let config = DatabaseConfigs::new().env("default_env", five_connections(abstract_adapter()));
    let hash = Env::url(PG).resolve_config(&config, None).unwrap();
    check("L380", &as_number(hash, ":max_connections"));
}

#[tokio::test]
async fn connection_adapters__merge_and_resolve_default_url_config__test_tiered_configs_with_database_url(
) {
    if known_gap(OracleDialect::Sqlite, "database-url-tiered") {
        return;
    }
    if known_gap(OracleDialect::Postgres, "database-url-tiered") {
        return;
    }
    let _cx = Cx::new(&[]).await;
    // `default_env` holds two configurations; `DATABASE_URL` is laid over the primary one only.
    let config = DatabaseConfigs::new()
        .named(
            "default_env",
            "primary",
            five_connections(abstract_adapter()),
        )
        .named(
            "default_env",
            "animals",
            five_connections(abstract_adapter()),
        );
    let resolved = config.resolve_all("default_env", Some(PG)).unwrap();
    let primary = resolved.iter().find(|(env, _)| env == "default_env");
    let primary = rails_hash(&primary.unwrap().1);
    check("L402", &as_number(primary, ":max_connections"));
    let animals = config.find_db_config("animals", "default_env").unwrap();
    check(
        "L408",
        &as_number(rails_hash(&animals.url), ":max_connections"),
    );
}

#[tokio::test]
async fn connection_adapters__merge_and_resolve_default_url_config__test_separate_database_env_vars(
) {
    if known_gap(OracleDialect::Sqlite, "database-url-tiered") {
        return;
    }
    if known_gap(OracleDialect::Postgres, "database-url-tiered") {
        return;
    }
    let _cx = Cx::new(&[]).await;
    // `PRIMARY_DATABASE_URL` and `ANIMALS_DATABASE_URL` are each configuration's own URL, over `DATABASE_URL`.
    let config = DatabaseConfigs::new()
        .named(
            "default_env",
            "primary",
            five_connections(abstract_adapter()),
        )
        .named(
            "default_env",
            "animals",
            five_connections(abstract_adapter()),
        );
    let named = |name: &str, url: &str| {
        let resolved = config.resolve_all("default_env", Some(url)).unwrap();
        let mut all = DatabaseConfigs::new();
        for own in config.configurations() {
            all = all.named(&own.env_name, &own.name, own.url);
        }
        for (env, url) in resolved {
            all = all.env(&env, url);
        }
        let found = all.find_db_config(name, "default_env").unwrap();
        found.database().map(str::to_owned)
    };
    check("L425", &named("primary", "postgres://localhost/primary"));
    check("L429", &named("animals", "postgres://localhost/animals"));
}

#[tokio::test]
async fn connection_adapters__merge_and_resolve_default_url_config__test_does_not_change_other_environments(
) {
    let _cx = Cx::new(&[]).await;
    let production = DatabaseUrl {
        host: Some("localhost".into()),
        ..abstract_database("not_foo")
    };
    let config = DatabaseConfigs::new()
        .env("production", production)
        .env("default_env", DatabaseUrl::default());
    let env = Env::url(PG);
    check("L440", &env.resolve_db_config("production", &config));
    check("L444", &env.resolve_db_config("default_env", &config));
}

/// `ENV["DATABASE_URL"] = url; resolve_db_config(:production, {})`, the scheme of `url` read with `adapters`
/// (`ActiveRecord.protocol_adapters`).
fn production_url(url: &str, adapters: &Adapters) -> loco_orm::Result<Value> {
    let config = DatabaseConfigs::new().env("production", DatabaseUrl::parse_any(url, adapters)?);
    let env = Env {
        rails_env: Some("production"),
        ..Env::default()
    };
    env.resolve_db_config("production", &config)
}

#[tokio::test]
async fn connection_adapters__merge_and_resolve_default_url_config__test_protocol_adapter_mapping_is_used_and_can_be_updated(
) {
    let _cx = Cx::new(&[]).await;
    let adapters = Adapters::new().alias("potato", Dialect::Postgres);
    check(
        "L479",
        &production_url("potato://localhost/exampledb", &adapters),
    );
}

#[tokio::test]
async fn connection_adapters__merge_and_resolve_default_url_config__test_protocol_adapter_mapping_translates_underscores_to_dashes(
) {
    let _cx = Cx::new(&[]).await;
    // `protocol_adapters.custom_protocol = "postgresql"` answers the URL scheme `custom-protocol`.
    let adapters = Adapters::new().alias("custom_protocol", Dialect::Postgres);
    check(
        "L490",
        &production_url("custom-protocol://localhost/exampledb", &adapters),
    );
}

#[tokio::test]
async fn connection_adapters__merge_and_resolve_default_url_config__test_protocol_adapter_mapping_handles_sqlite3_file_urls(
) {
    let _cx = Cx::new(&[]).await;
    let adapters = Adapters::new().alias("custom_protocol", Dialect::Sqlite);
    check(
        "L501",
        &production_url("custom-protocol:/path/to/db.sqlite3", &adapters),
    );
}

#[tokio::test]
async fn connection_adapters__merge_and_resolve_default_url_config__test_resolver_with_database_uri_and_unknown_symbol_key(
) {
    let _cx = Cx::new(&[]).await;
    let config = DatabaseConfigs::new().env("not_production", abstract_database("not_foo"));
    // The URL is the current environment's (`default_env`); `production` is not configured.
    check_err(
        "L113",
        &Env::url(PG).resolve_db_config("production", &config),
    );
}
