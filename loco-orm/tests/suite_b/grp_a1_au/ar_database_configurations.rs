//! `database_configurations/resolver_test.rb` and
//! `connection_adapters/merge_and_resolve_default_url_config_test.rb` url rows (unit AR, D2020):
//! each test is named after its manifest id and asks `DatabaseUrl` / `DatabaseConfigs` the
//! question the Rails test asked. A Rails config hash is typed parts here; an adapter that is not
//! one of ours is an `Error::Configuration`, not a late `AdapterNotFound`.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]
#![allow(non_snake_case)]

use loco_orm::database_url::{Adapters, DatabaseConfigs, DatabaseUrl};
use loco_orm::{Dialect, Error};

fn parse(url: &str) -> DatabaseUrl {
    DatabaseUrl::parse(url).unwrap()
}

macro_rules! row {
    ($name:ident, $body:expr) => {
        #[test]
        fn $name() {
            #[allow(clippy::redundant_closure_call)]
            ($body)();
        }
    };
}

// ---- resolver_test ----------------------------------------------------------------------

row!(
    database_configurations__resolver__test_url_invalid_adapter,
    || {
        let Err(Error::Configuration(message)) =
            DatabaseUrl::parse("ridiculous://foo?encoding=utf8")
        else {
            panic!("an unknown adapter must be rejected");
        };
        assert!(
            message.contains("nonexistent 'ridiculous' adapter"),
            "{message}"
        );
        assert!(message.contains("Available adapters are"), "{message}");
    }
);
row!(
    database_configurations__resolver__test_url_from_environment,
    || {
        let c = DatabaseConfigs::new()
            .env_url("production", "postgres://foo?encoding=utf8")
            .unwrap();
        let got = c.resolve("production", None).unwrap();
        assert_eq!(got.dialect, Some(Dialect::Postgres));
        assert_eq!(got.host.as_deref(), Some("foo"));
        assert_eq!(got.param("encoding"), Some("utf8"));
    }
);
row!(database_configurations__resolver__test_url_sub_key, || {
    let c = DatabaseConfigs::new()
        .env_url("production", "postgres://foo?encoding=utf8")
        .unwrap();
    let got = c.resolve("production", None).unwrap();
    assert_eq!(got.host.as_deref(), Some("foo"));
    assert_eq!(got.param("encoding"), Some("utf8"));
});
row!(
    database_configurations__resolver__test_url_sub_key_merges_correctly,
    || {
        // explicit adapter/host/pool beside a `url`: the url's parts win, the rest is kept.
        let base = DatabaseUrl {
            dialect: Some(Dialect::Sqlite),
            host: Some("bar".into()),
            params: vec![("max_connections".into(), "3".into())],
            ..DatabaseUrl::default()
        };
        let c = DatabaseConfigs::new().env("production", base);
        let got = c
            .resolve("production", Some("postgres://foo?encoding=utf8&"))
            .unwrap();
        assert_eq!(got.dialect, Some(Dialect::Postgres));
        assert_eq!(got.host.as_deref(), Some("foo"));
        assert_eq!(got.param("encoding"), Some("utf8"));
        assert_eq!(got.param("max_connections"), Some("3"));
        assert_eq!(got.params.len(), 2);
    }
);
row!(
    database_configurations__resolver__test_url_sub_key_merges_correctly_when_query_param,
    || {
        let got = parse("postgres:///?user=user&password=passwd&dbname=app");
        assert_eq!(got.host, None);
        assert_eq!(got.user.as_deref(), Some("user"));
        assert_eq!(got.password.as_deref(), Some("passwd"));
        assert_eq!(got.database_name(), Some("app"));
        assert_eq!(got.param("dbname"), Some("app"));
    }
);
row!(
    database_configurations__resolver__test_url_host_no_db,
    || {
        let got = parse("postgres://foo?encoding=utf8");
        assert_eq!(got.host.as_deref(), Some("foo"));
        assert_eq!(got.database, None);
        assert_eq!(got.param("encoding"), Some("utf8"));
    }
);
row!(
    database_configurations__resolver__test_url_missing_scheme,
    || {
        assert!(matches!(
            DatabaseUrl::parse("foo"),
            Err(Error::Configuration(_))
        ));
    }
);
row!(database_configurations__resolver__test_url_host_db, || {
    let got = parse("postgres://foo/bar?encoding=utf8");
    assert_eq!(got.host.as_deref(), Some("foo"));
    assert_eq!(got.database.as_deref(), Some("bar"));
    assert_eq!(got.param("encoding"), Some("utf8"));
});
row!(database_configurations__resolver__test_url_port, || {
    let got = parse("postgres://foo:123?encoding=utf8");
    assert_eq!(got.port, Some(123));
    assert_eq!(got.host.as_deref(), Some("foo"));
});
row!(
    database_configurations__resolver__test_encoded_password,
    || {
        let got = parse("postgres://foo:am%40z1ng_p%40ssw0rd%23%21@localhost/bar");
        assert_eq!(got.password.as_deref(), Some("am@z1ng_p@ssw0rd#!"));
    }
);
row!(
    database_configurations__resolver__test_url_with_authority_for_sqlite3,
    || {
        assert_eq!(
            parse("sqlite3:///foo_test").database.as_deref(),
            Some("/foo_test")
        );
    }
);
row!(
    database_configurations__resolver__test_url_absolute_path_for_sqlite3,
    || {
        assert_eq!(
            parse("sqlite3:/foo_test").database.as_deref(),
            Some("/foo_test")
        );
    }
);
row!(
    database_configurations__resolver__test_url_relative_path_for_sqlite3,
    || {
        assert_eq!(
            parse("sqlite3:foo_test").database.as_deref(),
            Some("foo_test")
        );
    }
);
row!(
    database_configurations__resolver__test_url_memory_db_for_sqlite3,
    || {
        assert_eq!(
            parse("sqlite3::memory:").database.as_deref(),
            Some(":memory:")
        );
    }
);
row!(
    database_configurations__resolver__test_url_sub_key_for_sqlite3,
    || {
        let c = DatabaseConfigs::new()
            .env_url("production", "sqlite3:foo?encoding=utf8")
            .unwrap();
        let got = c.resolve("production", None).unwrap();
        assert_eq!(got.dialect, Some(Dialect::Sqlite));
        assert_eq!(got.database.as_deref(), Some("foo"));
        assert_eq!(got.param("encoding"), Some("utf8"));
    }
);
// `establish_connection(Object.new)` raising TypeError: a non-string, non-config value cannot be
// passed to `DatabaseUrl::parse(&str)` or `DatabaseConfigs::env_url(&str, &str)` at all, so the
// rejection is the type checker's. Proposed to the coordinator as a compile-fail case.
row!(
    database_configurations__resolver__test_pool_config_with_invalid_type,
    || {
        // The runtime half: a value that is not a URL string (here, empty) is rejected.
        assert!(DatabaseUrl::parse("").is_err());
    }
);

// ---- merge_and_resolve_default_url_config_test -------------------------------------------

const M: &str = "connection_adapters__merge_and_resolve_default_url_config__";

row!(
    connection_adapters__merge_and_resolve_default_url_config__test_resolver_with_database_uri_and_supplied_url,
    || {
        let _ = M;
        let base = DatabaseUrl {
            dialect: Some(Dialect::Sqlite),
            database: Some("also_not_foo".into()),
            ..DatabaseUrl::default()
        };
        let c = DatabaseConfigs::new().env("production", base);
        // DATABASE_URL names not_foo; the explicitly supplied url wins over both.
        let got = c
            .resolve("production", Some("postgres://localhost/foo"))
            .unwrap();
        assert_eq!(got.dialect, Some(Dialect::Postgres));
        assert_eq!(got.database.as_deref(), Some("foo"));
        assert_eq!(got.host.as_deref(), Some("localhost"));
    }
);
row!(
    connection_adapters__merge_and_resolve_default_url_config__test_resolver_with_database_uri_containing_only_database_name,
    || {
        let base = DatabaseUrl {
            dialect: Some(Dialect::Postgres),
            database: Some("not_foo".into()),
            host: Some("localhost".into()),
            ..DatabaseUrl::default()
        };
        let c = DatabaseConfigs::new().env("test", base);
        let got = c.resolve("test", Some("foo")).unwrap();
        assert_eq!(got.dialect, Some(Dialect::Postgres));
        assert_eq!(got.database.as_deref(), Some("foo"));
        assert_eq!(got.host.as_deref(), Some("localhost"));
    }
);
row!(
    connection_adapters__merge_and_resolve_default_url_config__test_http_url,
    || {
        let got = parse("http://example.com/path");
        assert_eq!(got.verbatim.as_deref(), Some("http://example.com/path"));
        assert_eq!(got.host, None);
    }
);
row!(
    connection_adapters__merge_and_resolve_default_url_config__test_https_url,
    || {
        let got = parse("https://example.com");
        assert_eq!(got.verbatim.as_deref(), Some("https://example.com"));
    }
);
row!(
    connection_adapters__merge_and_resolve_default_url_config__test_url_with_hyphenated_scheme,
    || {
        let adapters = Adapters::new().alias("ibm-db", Dialect::Postgres);
        let url = DatabaseUrl::parse_with("ibm-db://localhost/foo", &adapters).unwrap();
        assert_eq!(url.dialect, Some(Dialect::Postgres));
        assert_eq!(url.database.as_deref(), Some("foo"));
        assert_eq!(url.host.as_deref(), Some("localhost"));
        // ...and with no alias registered it is the typed rejection.
        assert!(DatabaseUrl::parse("ibm-db://localhost/foo").is_err());
    }
);
row!(
    connection_adapters__merge_and_resolve_default_url_config__test_url_sub_key,
    || {
        let c = DatabaseConfigs::new()
            .env_url("default_env", "postgres://localhost/foo")
            .unwrap();
        let got = c.resolve("default_env", None).unwrap();
        assert_eq!(got.dialect, Some(Dialect::Postgres));
        assert_eq!(got.database.as_deref(), Some("foo"));
        assert_eq!(got.host.as_deref(), Some("localhost"));
    }
);
row!(
    connection_adapters__merge_and_resolve_default_url_config__test_url_removed_from_hash,
    || {
        // The `url` key is consumed into parts: the typed value has no `url` to leave behind.
        let c = DatabaseConfigs::new()
            .env_url("default_env", "postgres://localhost/foo")
            .unwrap();
        let got = c.resolve("default_env", None).unwrap();
        assert_eq!(got.verbatim, None);
        assert!(got.params.iter().all(|(k, _)| k != "url"));
    }
);
row!(
    connection_adapters__merge_and_resolve_default_url_config__test_url_with_equals_in_query_value,
    || {
        let got = parse("postgresql://localhost/foo?options=-cmyoption=on");
        assert_eq!(got.param("options"), Some("-cmyoption=on"));
        assert_eq!(got.database.as_deref(), Some("foo"));
    }
);
row!(
    connection_adapters__merge_and_resolve_default_url_config__test_database_url_with_ipv6_host_and_port,
    || {
        let c = DatabaseConfigs::new();
        let got = c
            .resolve("default_env", Some("postgres://[::1]:5454/foo"))
            .unwrap();
        assert_eq!(got.host.as_deref(), Some("::1"));
        assert_eq!(got.port, Some(5454));
        assert_eq!(got.database.as_deref(), Some("foo"));
    }
);
row!(
    connection_adapters__merge_and_resolve_default_url_config__test_url_sub_key_with_database_url,
    || {
        // DATABASE_URL names NOT_FOO, but the env's own `url` sub-key wins.
        let c = DatabaseConfigs::new()
            .env_url("default_env", "postgres://localhost/foo")
            .unwrap();
        let got = c
            .resolve("default_env", Some("postgres://localhost/NOT_FOO"))
            .unwrap();
        assert_eq!(got.database.as_deref(), Some("foo"));
    }
);
row!(
    connection_adapters__merge_and_resolve_default_url_config__test_no_url_sub_key_with_database_url_doesnt_trample_other_envs,
    || {
        let base = DatabaseUrl {
            dialect: Some(Dialect::Sqlite),
            database: Some("foo".into()),
            ..DatabaseUrl::default()
        };
        let c = DatabaseConfigs::new()
            .env("default_env", base)
            .env_url("other_env", "postgres://foohost/bardb")
            .unwrap();
        let all = c
            .resolve_all("default_env", Some("postgres://localhost/baz"))
            .unwrap();
        let find = |n: &str| all.iter().find(|(e, _)| e == n).unwrap().1.clone();
        let d = find("default_env");
        assert_eq!(d.database.as_deref(), Some("baz"));
        assert_eq!(d.dialect, Some(Dialect::Postgres));
        assert_eq!(d.host.as_deref(), Some("localhost"));
        let o = find("other_env");
        assert_eq!(o.database.as_deref(), Some("bardb"));
        assert_eq!(o.host.as_deref(), Some("foohost"));
    }
);
