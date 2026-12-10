//! `database_configurations/resolver_test.rb` (unit XN, D3300). Rails' `configuration_hash` is the
//! parts of the URL under their Rails keys (`:adapter`, `:host`, `:port`, ..); `rails_hash`
//! writes `DatabaseUrl` out the same way, so the recorded hash is compared whole. Rails'
//! `abstract` adapter is a scheme alias here (`Adapters::alias`); the adapter name reported is
//! the URL's own scheme. `test_url_missing_scheme` and `test_url_invalid_adapter` check the
//! error class; the recorded message lists the adapters installed in Rails (`abstract, fake,
//! mysql2, ...`), loco-orm lists the two it has, so the message is not compared (L19).
use loco_orm::database_url::{Adapters, DatabaseConfigs, DatabaseUrl};
use loco_orm::Dialect;
use loco_orm_conformance::oracle;
use loco_orm_conformance::prelude::*;
use serde_json::{json, Map, Value};

const P: &str = "database_configurations__resolver__test_";

fn adapters() -> Adapters {
    Adapters::new().alias("abstract", Dialect::Postgres)
}

fn scheme(url: &str) -> &str {
    url.split_once(':').map_or(url, |(s, _)| s)
}

fn parse(url: &str) -> DatabaseUrl {
    DatabaseUrl::parse_with(url, &adapters()).unwrap()
}

/// `configuration_hash`: the URL's parts under Rails' symbol keys.
fn rails_hash(adapter: &str, u: &DatabaseUrl) -> Value {
    let mut m = Map::new();
    m.insert(":adapter".into(), json!(adapter));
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

#[tokio::test]
async fn database_configurations__resolver__test_url_from_environment() {
    if oracle::rails_skipped() {
        return;
    }
    {
        let _cx = Cx::new(&[]).await;
        let url = "abstract://foo?encoding=utf8";
        let u = parse(url);
        check("L28", &rails_hash(scheme(url), &u));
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
        let u = parse(url);
        check("L38", &rails_hash(scheme(url), &u));
    }
}

#[tokio::test]
async fn database_configurations__resolver__test_url_sub_key_merges_correctly() {
    if oracle::rails_skipped() {
        return;
    }
    {
        let _cx = Cx::new(&[]).await;
        // `{ "url" => .., "adapter" => "sqlite3", "host" => "bar", "max_connections" => "3" }`: the
        // url's parts win, the rest of the hash is kept.
        let url = "abstract://foo?encoding=utf8&";
        let base = DatabaseUrl {
            dialect: Some(Dialect::Sqlite),
            host: Some("bar".into()),
            params: vec![("max_connections".into(), "3".into())],
            ..DatabaseUrl::default()
        };
        let u = parse(url).over(base);
        check("L49", &rails_hash(scheme(url), &u));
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
        let u = parse(url);
        check("L61", &rails_hash(scheme(url), &u));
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
        check("L71", &rails_hash(scheme(url), &u));
    }
}

#[tokio::test]
async fn database_configurations__resolver__test_url_missing_scheme() {
    if oracle::rails_skipped() {
        return;
    }
    {
        let _cx = Cx::new(&[]).await;
        check_err("L79", &DatabaseUrl::parse_with("foo", &adapters()));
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
        check("L86", &rails_hash(scheme(url), &u));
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
        check("L97", &rails_hash(scheme(url), &u));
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
        let u = parse(url);
        check("L139", &rails_hash(scheme(url), &u));
    }
}

#[tokio::test]
async fn database_configurations__resolver__test_url_invalid_adapter() {
    if oracle::rails_skipped() {
        return;
    }
    {
        let _cx = Cx::new(&[]).await;
        check_err(
            "L15",
            &DatabaseUrl::parse_with("ridiculous://foo?encoding=utf8", &adapters()),
        );
    }
}
