//! `DatabaseUrl` / `DatabaseConfigs`: Rails `resolver_test` and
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
        (u.user.as_deref(), u.password.as_deref(), u.database_name()),
        (Some("user"), Some("passwd"), Some("app"))
    );
    assert_eq!(u.database, None);
    assert_eq!(u.params.len(), 1);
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

/// `test_database_url_with_ipv6_host_and_port`: the brackets are not part of the host and the
/// colons inside them are not a port separator.
#[test]
fn ipv6_host_and_port() {
    let u = parse("postgres://[::1]:5454/foo");
    assert_eq!(u.host.as_deref(), Some("::1"));
    assert_eq!(u.port, Some(5454));
    assert_eq!(u.database.as_deref(), Some("foo"));
    let bare = parse("postgres://[::1]/foo");
    assert_eq!((bare.host.as_deref(), bare.port), (Some("::1"), None));
    assert!(matches!(
        DatabaseUrl::parse("postgres://[::1/foo"),
        Err(Error::Configuration(_))
    ));
}

/// `test_url_with_hyphenated_scheme`: `ibm-db://` is read as a scheme (adapter `ibm_db`); with no
/// such adapter registered it is a configuration error that names the adapter, not "no scheme".
#[test]
fn hyphenated_scheme_names_its_adapter() {
    let Err(Error::Configuration(message)) = DatabaseUrl::parse("ibm-db://localhost/foo") else {
        panic!("a hyphenated scheme with no adapter must be a configuration error");
    };
    assert!(message.contains("'ibm_db'"), "{message}");
}

/// `test_resolver_with_database_uri_containing_only_database_name` and `test_url_missing_scheme`:
/// `DATABASE_URL=foo` over an entry names its database; with no entry it is an invalid URL.
#[test]
fn a_bare_name_is_the_database_of_an_existing_entry() {
    let base = DatabaseUrl {
        dialect: Some(Dialect::Postgres),
        host: Some("localhost".into()),
        database: Some("not_foo".into()),
        ..DatabaseUrl::default()
    };
    let got = DatabaseConfigs::new()
        .env("test", base)
        .resolve("test", Some("foo"))
        .unwrap();
    assert_eq!(got.database.as_deref(), Some("foo"));
    assert_eq!(got.host.as_deref(), Some("localhost"));
    assert_eq!(got.dialect, Some(Dialect::Postgres));
    assert!(matches!(
        DatabaseConfigs::new().resolve("test", Some("foo")),
        Err(Error::Configuration(_))
    ));
}

/// `test_url_with_equals_in_query_value`: only the first `=` splits a query pair.
#[test]
fn equals_in_a_query_value() {
    let u = parse("postgresql://localhost/foo?options=-cmyoption=on");
    assert_eq!(u.param("options"), Some("-cmyoption=on"));
}

#[test]
fn sqlite_authority_and_typed_params() {
    let u = parse("sqlite3://localhost/foo.db");
    assert_eq!(
        (u.host.as_deref(), u.database.as_deref()),
        (Some("localhost"), Some("/foo.db"))
    );
    assert_eq!(
        parse("sqlite3:///abs/x.db").database.as_deref(),
        Some("/abs/x.db")
    );
    let u = parse("postgres://h/d?pool=5&a=b=c&bad=x");
    assert_eq!(u.param_as::<u32>("pool").unwrap(), Some(5));
    assert_eq!(u.param("a"), Some("b=c"));
    assert_eq!(u.param_as::<u32>("missing").unwrap(), None);
    assert!(u.param_as::<u32>("bad").is_err());
}

#[test]
fn adapter_aliases_map_a_scheme_to_a_builtin_adapter() {
    use loco_orm::database_url::Adapters;
    let adapters = Adapters::new().alias("Postgres-Extended", Dialect::Postgres);
    let u = DatabaseUrl::parse_with("postgres-extended://h:5/d", &adapters).unwrap();
    assert_eq!(
        (u.dialect, u.host.as_deref(), u.port),
        (Some(Dialect::Postgres), Some("h"), Some(5))
    );
    assert!(DatabaseUrl::parse_with("other://h/d", &adapters).is_err());
    assert!(DatabaseUrl::parse("postgres-extended://h/d").is_err());
}

/// The adapter of the URL replaces the entry's, by name and by dialect.
#[test]
fn the_adapter_of_a_url_wins_whole() {
    let sqlite = DatabaseUrl {
        adapter: Some("sqlite3".into()),
        dialect: Some(loco_orm::Dialect::Sqlite),
        ..DatabaseUrl::default()
    };
    let over = |url: &str| {
        let adapters = loco_orm::database_url::Adapters::new();
        let url = DatabaseUrl::parse_any(url, &adapters).unwrap();
        let laid = url.over(sqlite.clone());
        (laid.adapter, laid.dialect)
    };
    assert_eq!(over("other://h/x"), (Some("other".to_owned()), None));
    assert_eq!(
        over("postgres://h/x"),
        (
            Some("postgresql".to_owned()),
            Some(loco_orm::Dialect::Postgres)
        )
    );
    let known = DatabaseUrl::parse("postgres://h/x")
        .unwrap()
        .over(sqlite.clone());
    assert_eq!(
        (known.adapter, known.dialect),
        (None, Some(loco_orm::Dialect::Postgres))
    );
}

/// Rails lays `<NAME>_DATABASE_URL` over each configuration of the current environment and `DATABASE_URL` over the
/// primary one: the settings beside the URL stay.
#[test]
fn each_named_configuration_has_its_own_url() {
    let entry = |text: &str| {
        let mut entry = DatabaseUrl::parse(text).unwrap();
        entry.params.push(("max_connections".into(), "7".into()));
        entry
    };
    let configs = || {
        DatabaseConfigs::new()
            .named("production", "primary", entry("postgres://h/one"))
            .named("production", "animals", entry("postgres://h/two"))
            .named_url("production", "fixed", "postgres://h/three")
            .unwrap()
            .named("test", "primary", entry("postgres://h/four"))
    };
    let shown = |configs: &DatabaseConfigs| -> Vec<String> {
        let all = configs.configurations();
        all.iter()
            .map(|c| {
                format!(
                    "{}.{} {} {}",
                    c.env_name,
                    c.name,
                    c.database().unwrap_or("-"),
                    c.url.param("max_connections").unwrap_or("-")
                )
            })
            .collect()
    };
    let urls = |set: &'static [(&'static str, &'static str)]| {
        move |name: &str| {
            let found = set.iter().find(|(key, _)| *key == name);
            found.map(|(_, url)| (*url).to_owned())
        }
    };
    let shared = urls(&[("DATABASE_URL", "postgres://h/env")]);
    assert_eq!(
        shown(&configs().with_urls("production", shared).unwrap()),
        [
            "production.primary env 7",
            "production.animals two 7",
            "production.fixed three -",
            "test.primary four 7"
        ]
    );
    let own = urls(&[
        ("DATABASE_URL", "postgres://h/env"),
        ("PRIMARY_DATABASE_URL", "postgres://h/first"),
        ("ANIMALS_DATABASE_URL", "postgres://h/zoo"),
        ("FIXED_DATABASE_URL", "postgres://h/unread"),
    ]);
    assert_eq!(
        shown(&configs().with_urls("production", own).unwrap()),
        [
            "production.primary first 7",
            "production.animals zoo 7",
            "production.fixed three -",
            "test.primary four 7"
        ]
    );
    // An environment with no entry has its primary from the URL; an empty variable is unset.
    let staging = configs().with_urls("staging", shared).unwrap();
    assert_eq!(
        staging
            .find_db_config("primary", "staging")
            .unwrap()
            .database(),
        Some("env")
    );
    let empty = urls(&[("DATABASE_URL", "")]);
    assert_eq!(
        shown(&configs().with_urls("production", empty).unwrap())[0],
        "production.primary one 7"
    );
    // `resolve` answers the primary of an environment of named configurations.
    let primary = configs()
        .resolve("production", Some("postgres://h/env"))
        .unwrap();
    assert_eq!(
        (primary.database_name(), primary.param("max_connections")),
        (Some("env"), Some("7"))
    );
}
