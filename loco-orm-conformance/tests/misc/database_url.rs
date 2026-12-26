//! `connection_adapters/merge_and_resolve_default_url_config_test.rb`, the `DATABASE_URL`
//! rows (unit XE, D2400). A Rails config hash is `DatabaseConfigs` entries; what the test puts in `ENV` is an
//! [`Env`] (`database_url_env.rs`), and the settings are written out as Rails' `configuration_hash` by [`rails_hash`].
use crate::database_url_env::{abstract_database, rails_hash, Env};
use loco_orm::database_url::{Adapters, DatabaseConfigs, DatabaseUrl};
use loco_orm_conformance::oracle::{known_gap, Dialect as OracleDialect};
use loco_orm_conformance::prelude::*;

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
    // A URL asked for by name is the whole answer: neither `DATABASE_URL` nor an entry is laid under it.
    let config = DatabaseConfigs::new()
        .env("production", abstract_database("also_not_foo"))
        .env_url("default_env", "postgres://localhost/foo")
        .unwrap();
    let env = Env::url("abstract://not-localhost/not_foo");
    check("L124", &env.resolve_db_config("default_env", &config));
}

#[tokio::test]
async fn connection_adapters__merge_and_resolve_default_url_config__test_resolver_with_database_uri_containing_only_database_name(
) {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    // The entry's `adapter: "postgres"` is no adapter name of Rails or loco-orm: it is kept as it is.
    let config = DatabaseConfigs::new().env(
        "test",
        DatabaseUrl {
            adapter: Some("postgres".into()),
            database: Some("not_foo".into()),
            host: Some("localhost".into()),
            ..DatabaseUrl::default()
        },
    );
    let env = Env {
        rails_env: Some("test"),
        ..Env::url("foo")
    };
    check("L135", &env.resolve_db_config("test", &config));
}

#[tokio::test]
async fn connection_adapters__merge_and_resolve_default_url_config__test_jdbc_url() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let got = own_url("jdbc:postgres://localhost/foo");
    check("L141", &rails_hash(&got));
}

#[tokio::test]
async fn connection_adapters__merge_and_resolve_default_url_config__test_http_url() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let got = own_url("http://example.com/path");
    check("L147", &rails_hash(&got));
}

#[tokio::test]
async fn connection_adapters__merge_and_resolve_default_url_config__test_https_url() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let got = own_url("https://example.com");
    check("L153", &rails_hash(&got));
}

#[tokio::test]
async fn connection_adapters__merge_and_resolve_default_url_config__test_url_with_hyphenated_scheme(
) {
    if rails_skipped() {
        return;
    }
    if known_gap(OracleDialect::Sqlite, "url-over-adapter") {
        return;
    }
    if known_gap(OracleDialect::Postgres, "url-over-adapter") {
        return;
    }
    let _cx = Cx::new(&[]).await;
    // `register("ibm_db", ..)`: the scheme `ibm-db` is that adapter, and the URL's parts win over the entry's.
    let entry = DatabaseUrl {
        host: Some("localhost".into()),
        ..abstract_database("not_foo")
    };
    let url = DatabaseUrl::parse_any("ibm-db://localhost/foo", &Adapters::new()).unwrap();
    check("L176", &rails_hash(&url.over(entry)));
}

#[tokio::test]
async fn connection_adapters__merge_and_resolve_default_url_config__test_url_sub_key() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let config = DatabaseConfigs::new()
        .env_url("default_env", "postgres://localhost/foo")
        .unwrap();
    check("L200", &Env::default().resolve_config(&config, None));
}

#[tokio::test]
async fn connection_adapters__merge_and_resolve_default_url_config__test_url_removed_from_hash() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let config = DatabaseConfigs::new()
        .env_url("default_env", "postgres://localhost/foo")
        .unwrap();
    // The hash Rails looked for `:url` in, compared whole.
    check(
        "L207",
        &Env::default().resolve_db_config("default_env", &config),
    );
}

#[tokio::test]
async fn connection_adapters__merge_and_resolve_default_url_config__test_url_with_equals_in_query_value(
) {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let config = DatabaseConfigs::new()
        .env_url(
            "default_env",
            "postgresql://localhost/foo?options=-cmyoption=on",
        )
        .unwrap();
    check("L214", &Env::default().resolve_config(&config, None));
}

#[tokio::test]
async fn connection_adapters__merge_and_resolve_default_url_config__test_database_url_with_ipv6_host_and_port(
) {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let env = Env::url("postgres://[::1]:5454/foo");
    check("L285", &env.resolve_config(&DatabaseConfigs::new(), None));
}

#[tokio::test]
async fn connection_adapters__merge_and_resolve_default_url_config__test_url_sub_key_with_database_url(
) {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    // The entry's own `url` key wins over `DATABASE_URL`.
    let config = DatabaseConfigs::new()
        .env_url("default_env", "postgres://localhost/foo")
        .unwrap();
    let env = Env::url("abstract://localhost/NOT_FOO");
    check("L299", &env.resolve_config(&config, None));
}

#[tokio::test]
async fn connection_adapters__merge_and_resolve_default_url_config__test_no_url_sub_key_with_database_url_doesnt_trample_other_envs(
) {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let config = DatabaseConfigs::new()
        .env("default_env", abstract_database("foo"))
        .env_url("other_env", "postgres://foohost/bardb")
        .unwrap();
    let env = Env::url("postgres://localhost/baz");
    check("L319", &env.resolve_config(&config, Some("default_env")));
    check("L320", &env.resolve_config(&config, Some("other_env")));
}
