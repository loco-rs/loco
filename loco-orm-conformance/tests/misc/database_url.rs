//! `connection_adapters/merge_and_resolve_default_url_config_test.rb`, the `DATABASE_URL`
//! rows (unit XE, D2400). A Rails config hash is `DatabaseConfigs` entries; `ENV["DATABASE_URL"]`
//! is the URL the caller passes to `resolve` (no ambient state). Rails' `configuration_hash`
//! is the typed parts written under their symbol keys; the adapter name is the config's own
//! `adapter:` or the URL's scheme with `postgres` read as `postgresql`.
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

/// `resolve_config({ "production" => { "adapter" => "abstract", "url" => url } }, "production")`.
fn own_url(url: &str) -> DatabaseUrl {
    let own = DatabaseUrl {
        adapter: Some("abstract".into()),
        ..DatabaseUrl::parse(url).unwrap()
    };
    DatabaseConfigs::new()
        .env("production", own)
        .resolve("production", None)
        .unwrap()
}

const P: &str = "connection_adapters__merge_and_resolve_default_url_config__test_";

#[tokio::test]
async fn connection_adapters__merge_and_resolve_default_url_config__test_resolver_with_database_uri_and_supplied_url(
) {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let c = DatabaseConfigs::new().env("production", config(Dialect::Postgres, "also_not_foo"));
    let url = "postgres://localhost/foo";
    check(
        "L124",
        &rails_hash(
            adapter_of(url),
            &c.resolve("production", Some(url)).unwrap(),
        ),
    );
}

#[tokio::test]
async fn connection_adapters__merge_and_resolve_default_url_config__test_resolver_with_database_uri_containing_only_database_name(
) {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let base = DatabaseUrl {
        host: Some("localhost".into()),
        ..config(Dialect::Postgres, "not_foo")
    };
    let c = DatabaseConfigs::new().env("test", base);
    // The config's own `adapter: "postgres"` is kept; `DATABASE_URL=foo` has no scheme.
    check(
        "L135",
        &rails_hash("postgres", &c.resolve("test", Some("foo")).unwrap()),
    );
}

#[tokio::test]
async fn connection_adapters__merge_and_resolve_default_url_config__test_jdbc_url() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let got = own_url("jdbc:postgres://localhost/foo");
    check("L141", &rails_hash(got.adapter.as_deref().unwrap(), &got));
}

#[tokio::test]
async fn connection_adapters__merge_and_resolve_default_url_config__test_http_url() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let got = own_url("http://example.com/path");
    check("L147", &rails_hash(got.adapter.as_deref().unwrap(), &got));
}

#[tokio::test]
async fn connection_adapters__merge_and_resolve_default_url_config__test_https_url() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let got = own_url("https://example.com");
    check("L153", &rails_hash(got.adapter.as_deref().unwrap(), &got));
}

#[tokio::test]
async fn connection_adapters__merge_and_resolve_default_url_config__test_url_with_hyphenated_scheme(
) {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    // `register("ibm_db", ..)`: the hyphenated scheme `ibm-db` is that adapter.
    let adapters = Adapters::new().alias("ibm-db", Dialect::Postgres);
    let got = DatabaseUrl::parse_with("ibm-db://localhost/foo", &adapters).unwrap();
    check("L176", &rails_hash("ibm_db", &got));
}

#[tokio::test]
async fn connection_adapters__merge_and_resolve_default_url_config__test_url_sub_key() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let url = "postgres://localhost/foo";
    let c = DatabaseConfigs::new().env_url("default_env", url).unwrap();
    check(
        "L200",
        &rails_hash(adapter_of(url), &c.resolve("default_env", None).unwrap()),
    );
}

#[tokio::test]
async fn connection_adapters__merge_and_resolve_default_url_config__test_url_removed_from_hash() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let url = "postgres://localhost/foo";
    let c = DatabaseConfigs::new().env_url("default_env", url).unwrap();
    check(
        "L207",
        &rails_hash(adapter_of(url), &c.resolve("default_env", None).unwrap()),
    );
}

#[tokio::test]
async fn connection_adapters__merge_and_resolve_default_url_config__test_url_with_equals_in_query_value(
) {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let url = "postgresql://localhost/foo?options=-cmyoption=on";
    let c = DatabaseConfigs::new().env_url("default_env", url).unwrap();
    check(
        "L214",
        &rails_hash(adapter_of(url), &c.resolve("default_env", None).unwrap()),
    );
}

#[tokio::test]
async fn connection_adapters__merge_and_resolve_default_url_config__test_database_url_with_ipv6_host_and_port(
) {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let url = "postgres://[::1]:5454/foo";
    let got = DatabaseConfigs::new()
        .resolve("default_env", Some(url))
        .unwrap();
    check("L285", &rails_hash(adapter_of(url), &got));
}

#[tokio::test]
async fn connection_adapters__merge_and_resolve_default_url_config__test_url_sub_key_with_database_url(
) {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let sub = "postgres://localhost/foo";
    let c = DatabaseConfigs::new().env_url("default_env", sub).unwrap();
    // `DATABASE_URL=abstract://localhost/NOT_FOO`: the env's own `url` key wins.
    let got = c
        .resolve("default_env", Some("postgres://localhost/NOT_FOO"))
        .unwrap();
    check("L299", &rails_hash(adapter_of(sub), &got));
}

#[tokio::test]
async fn connection_adapters__merge_and_resolve_default_url_config__test_no_url_sub_key_with_database_url_doesnt_trample_other_envs(
) {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let other = "postgres://foohost/bardb";
    let c = DatabaseConfigs::new()
        .env("default_env", config(Dialect::Postgres, "foo"))
        .env_url("other_env", other)
        .unwrap();
    let env_url = "postgres://localhost/baz";
    let all = c.resolve_all("default_env", Some(env_url)).unwrap();
    let find = |n: &str| all.iter().find(|(e, _)| e == n).unwrap().1.clone();
    check(
        "L319",
        &rails_hash(adapter_of(env_url), &find("default_env")),
    );
    check("L320", &rails_hash(adapter_of(other), &find("other_env")));
}
