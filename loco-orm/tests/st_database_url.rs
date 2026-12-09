//! `DatabaseUrl` / `DatabaseConfigs` (unit ST, D1001): Rails `resolver_test` and
//! `merge_and_resolve_default_url_config_test` as typed values. Pure, so no database runs.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::database_url::{DatabaseConfigs, DatabaseUrl};
use loco_orm::{Dialect, Error};

fn parse(url: &str) -> DatabaseUrl {
    DatabaseUrl::parse(url).unwrap()
}

#[test]
fn host_database_port_and_query() {
    let u = parse("postgres://foo:123/bar?encoding=utf8");
    assert_eq!(u.dialect, Some(Dialect::Postgres));
    assert_eq!(u.host.as_deref(), Some("foo"));
    assert_eq!(u.port, Some(123));
    assert_eq!(u.database.as_deref(), Some("bar"));
    assert_eq!(u.param("encoding"), Some("utf8"));
    let no_db = parse("postgresql://foo?encoding=utf8");
    assert_eq!(no_db.database, None);
    assert_eq!(no_db.host.as_deref(), Some("foo"));
}

#[test]
fn query_credentials_and_trailing_ampersand() {
    let u = parse("postgres:///?user=user&password=passwd&dbname=app");
    assert_eq!(u.host, None);
    assert_eq!(
        (
            u.user.as_deref(),
            u.password.as_deref(),
            u.database.as_deref()
        ),
        (Some("user"), Some("passwd"), Some("app"))
    );
    assert!(u.params.is_empty());
    assert_eq!(parse("postgres://foo?encoding=utf8&").params.len(), 1);
}

#[test]
fn encoded_password() {
    let u = parse("postgres://foo:am%40z1ng_p%40ssw0rd%23%21@localhost/bar");
    assert_eq!(u.user.as_deref(), Some("foo"));
    assert_eq!(u.password.as_deref(), Some("am@z1ng_p@ssw0rd#!"));
    assert_eq!(u.host.as_deref(), Some("localhost"));
}

#[test]
fn sqlite_paths() {
    assert_eq!(
        parse("sqlite3:///foo_test").database.as_deref(),
        Some("/foo_test")
    );
    assert_eq!(
        parse("sqlite3:/foo_test").database.as_deref(),
        Some("/foo_test")
    );
    assert_eq!(
        parse("sqlite3:foo_test").database.as_deref(),
        Some("foo_test")
    );
    assert_eq!(
        parse("sqlite3::memory:").database.as_deref(),
        Some(":memory:")
    );
    let u = parse("sqlite3:foo?encoding=utf8");
    assert_eq!(
        (u.dialect, u.param("encoding")),
        (Some(Dialect::Sqlite), Some("utf8"))
    );
}

#[test]
fn bad_urls_are_configuration_errors() {
    for url in [
        "foo",
        "ridiculous://foo?encoding=utf8",
        "postgres://foo:notaport/x",
    ] {
        assert!(
            matches!(DatabaseUrl::parse(url), Err(Error::Configuration(_))),
            "{url}"
        );
    }
}

#[test]
fn url_beats_explicit_keys_and_keeps_the_rest() {
    let base = DatabaseUrl {
        dialect: Some(Dialect::Sqlite),
        host: Some("bar".into()),
        params: vec![("max_connections".into(), "3".into())],
        ..DatabaseUrl::default()
    };
    let merged = parse("postgres://foo?encoding=utf8&").over(base);
    assert_eq!(merged.dialect, Some(Dialect::Postgres));
    assert_eq!(merged.host.as_deref(), Some("foo"));
    assert_eq!(merged.param("max_connections"), Some("3"));
    assert_eq!(merged.param("encoding"), Some("utf8"));
}

#[test]
fn configs_resolve_per_environment() {
    let configs = DatabaseConfigs::new()
        .env("test", parse("postgres://localhost/test_db"))
        .env("production", parse("postgres://prod/app"));
    // No URL: the entry as written.
    assert_eq!(
        configs.resolve("test", None).unwrap().database.as_deref(),
        Some("test_db")
    );
    // A URL found by the caller (DATABASE_URL) wins over the entry, part by part.
    let r = configs
        .resolve("test", Some("postgres://localhost/foo"))
        .unwrap();
    assert_eq!(
        (r.host.as_deref(), r.database.as_deref()),
        (Some("localhost"), Some("foo"))
    );
    let r = configs
        .resolve("production", Some("postgres://other"))
        .unwrap();
    assert_eq!(
        (r.host.as_deref(), r.database.as_deref()),
        (Some("other"), Some("app"))
    );
    // An environment with no entry resolves to the URL alone; with neither it is an error.
    assert_eq!(
        configs
            .resolve("staging", Some("postgres://h/x"))
            .unwrap()
            .host
            .as_deref(),
        Some("h")
    );
    assert!(matches!(
        configs.resolve("staging", None),
        Err(Error::Configuration(_))
    ));
}

#[test]
fn unrecognised_schemes_stay_verbatim() {
    for url in [
        "jdbc:postgres://foo/bar?encoding=utf8",
        "http://example.com/db",
        "https://example.com/db?x=1",
    ] {
        let u = parse(url);
        assert_eq!(u.verbatim.as_deref(), Some(url));
        assert_eq!((u.dialect, u.host, u.database), (None, None, None));
    }
    // The URL wins in a merge, like any other part.
    let merged = parse("jdbc:postgres://foo/bar").over(DatabaseUrl::default());
    assert_eq!(merged.verbatim.as_deref(), Some("jdbc:postgres://foo/bar"));
    // Other unknown schemes are still refused up front.
    assert!(DatabaseUrl::parse("ridiculous://foo").is_err());
}
