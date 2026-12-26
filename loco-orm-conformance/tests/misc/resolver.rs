//! `database_configurations/resolver_test.rb` (unit XN, D3300). Rails' `configuration_hash` is the
//! parts of the URL under their Rails keys (`:adapter`, `:host`, `:port`, ..), written by [`rails_hash`], so the
//! recorded hash is compared whole. `abstract` is an adapter loco-orm does not have: `DatabaseUrl::parse_any` keeps its
//! name, as Rails' resolver does.
use crate::database_url_env::rails_hash;
use loco_orm::database_url::{Adapters, DatabaseConfigs, DatabaseUrl};
use loco_orm::Dialect;
use loco_orm_conformance::oracle::{self, known_gap, Dialect as OracleDialect};
use loco_orm_conformance::prelude::*;

/// `resolve_db_config url`.
fn parse(url: &str) -> DatabaseUrl {
    DatabaseUrl::parse_any(url, &Adapters::new()).unwrap()
}

/// `resolve_db_config :production, "production" => url`.
fn production(url: &str) -> DatabaseUrl {
    DatabaseConfigs::new()
        .env("production", parse(url))
        .resolve("production", None)
        .unwrap()
}

#[tokio::test]
async fn database_configurations__resolver__test_url_from_environment() {
    if oracle::rails_skipped() {
        return;
    }
    {
        let _cx = Cx::new(&[]).await;
        let url = "abstract://foo?encoding=utf8";
        let u = production(url);
        check("L28", &rails_hash(&u));
    }
}

#[tokio::test]
async fn database_configurations__resolver__test_url_sub_key() {
    if oracle::rails_skipped() {
        return;
    }
    {
        let _cx = Cx::new(&[]).await;
        let url = "abstract://foo?encoding=utf8";
        let u = production(url);
        check("L38", &rails_hash(&u));
    }
}

#[tokio::test]
async fn database_configurations__resolver__test_url_sub_key_merges_correctly() {
    if oracle::rails_skipped() {
        return;
    }
    if known_gap(OracleDialect::Sqlite, "url-over-adapter") {
        return;
    }
    if known_gap(OracleDialect::Postgres, "url-over-adapter") {
        return;
    }
    {
        let _cx = Cx::new(&[]).await;
        // `{ "url" => .., "adapter" => "sqlite3", "host" => "bar", "max_connections" => "3" }`: the
        // url's parts win, the rest of the hash is kept.
        let url = "abstract://foo?encoding=utf8&";
        let base = DatabaseUrl {
            dialect: Some(Dialect::Sqlite),
            adapter: Some("sqlite3".into()),
            host: Some("bar".into()),
            params: vec![("max_connections".into(), "3".into())],
            ..DatabaseUrl::default()
        };
        let u = parse(url).over(base);
        check("L49", &rails_hash(&u));
    }
}

#[tokio::test]
async fn database_configurations__resolver__test_url_sub_key_merges_correctly_when_query_param() {
    if oracle::rails_skipped() {
        return;
    }
    {
        let _cx = Cx::new(&[]).await;
        let url = "abstract:///?user=user&password=passwd&dbname=app";
        let u = production(url);
        check("L61", &rails_hash(&u));
    }
}

#[tokio::test]
async fn database_configurations__resolver__test_url_host_no_db() {
    if oracle::rails_skipped() {
        return;
    }
    {
        let _cx = Cx::new(&[]).await;
        let url = "abstract://foo?encoding=utf8";
        let u = parse(url);
        check("L71", &rails_hash(&u));
    }
}

#[tokio::test]
async fn database_configurations__resolver__test_url_missing_scheme() {
    if oracle::rails_skipped() {
        return;
    }
    {
        let _cx = Cx::new(&[]).await;
        check_err("L79", &DatabaseUrl::parse_any("foo", &Adapters::new()));
    }
}

#[tokio::test]
async fn database_configurations__resolver__test_url_host_db() {
    if oracle::rails_skipped() {
        return;
    }
    {
        let _cx = Cx::new(&[]).await;
        let url = "abstract://foo/bar?encoding=utf8";
        let u = parse(url);
        check("L86", &rails_hash(&u));
    }
}

#[tokio::test]
async fn database_configurations__resolver__test_url_port() {
    if oracle::rails_skipped() {
        return;
    }
    {
        let _cx = Cx::new(&[]).await;
        let url = "abstract://foo:123?encoding=utf8";
        let u = parse(url);
        check("L97", &rails_hash(&u));
    }
}

#[tokio::test]
async fn database_configurations__resolver__test_encoded_password() {
    if oracle::rails_skipped() {
        return;
    }
    {
        let _cx = Cx::new(&[]).await;
        let u = parse("abstract://foo:am%40z1ng_p%40ssw0rd%23%21@localhost/bar");
        check("L110", &u.password);
    }
}

#[tokio::test]
async fn database_configurations__resolver__test_url_with_authority_for_sqlite3() {
    if oracle::rails_skipped() {
        return;
    }
    {
        let _cx = Cx::new(&[]).await;
        let u = parse("sqlite3:///foo_test");
        check("L116", &u.database);
    }
}

#[tokio::test]
async fn database_configurations__resolver__test_url_absolute_path_for_sqlite3() {
    if oracle::rails_skipped() {
        return;
    }
    {
        let _cx = Cx::new(&[]).await;
        let u = parse("sqlite3:/foo_test");
        check("L122", &u.database);
    }
}

#[tokio::test]
async fn database_configurations__resolver__test_url_relative_path_for_sqlite3() {
    if oracle::rails_skipped() {
        return;
    }
    {
        let _cx = Cx::new(&[]).await;
        let u = parse("sqlite3:foo_test");
        check("L128", &u.database);
    }
}

#[tokio::test]
async fn database_configurations__resolver__test_url_memory_db_for_sqlite3() {
    if oracle::rails_skipped() {
        return;
    }
    {
        let _cx = Cx::new(&[]).await;
        let u = parse("sqlite3::memory:");
        check("L133", &u.database);
    }
}

#[tokio::test]
async fn database_configurations__resolver__test_url_sub_key_for_sqlite3() {
    if oracle::rails_skipped() {
        return;
    }
    {
        let _cx = Cx::new(&[]).await;
        let url = "sqlite3:foo?encoding=utf8";
        let u = production(url);
        check("L139", &rails_hash(&u));
    }
}

#[tokio::test]
async fn database_configurations__resolver__test_url_invalid_adapter() {
    if oracle::rails_skipped() {
        return;
    }
    if known_gap(OracleDialect::Sqlite, "connect-adapter-message") {
        return;
    }
    if known_gap(OracleDialect::Postgres, "connect-adapter-message") {
        return;
    }
    {
        let _cx = Cx::new(&[]).await;
        // `Base.connection_handler.establish_connection url`.
        let refused = loco_orm::Db::connect("ridiculous://foo?encoding=utf8")
            .await
            .map(|_| ());
        check_err("L15", &refused);
        let message = match refused {
            Err(loco_orm::Error::Configuration(message)) => message,
            other => format!("{other:?}"),
        };
        // The adapters a message lists are those that exist: two here, six in the recorded run.
        check(
            "L19",
            &message.replace(
                "are: postgresql, sqlite3.",
                "are: abstract, fake, mysql2, postgresql, sqlite3, trilogy.",
            ),
        );
    }
}
