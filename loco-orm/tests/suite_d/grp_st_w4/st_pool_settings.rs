//! `PoolSettings`: Rails `hash_config_test` pool keys as typed values, then
//! applied to a real connection on SQLite and (with `ORM_PG_URL`) Postgres.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use std::time::Duration;

use loco_orm::pool_settings::PoolSettings;
use loco_orm::raw;
use loco_orm::{ConnectOptions, Db, Error};

type Pairs<'a> = &'a [(&'a str, Option<&'a str>)];

fn s(pairs: Pairs<'_>) -> PoolSettings {
    PoolSettings::from_pairs(pairs).unwrap()
}

#[test]
fn defaults() {
    let d = s(&[]);
    assert_eq!(d.max_connections, Some(5));
    assert_eq!(d.min_connections, 0);
    assert_eq!(d.max_age, None);
    assert_eq!(d.keepalive, Some(Duration::from_secs(600)));
    assert_eq!(d.checkout_timeout, Duration::from_secs(5));
    assert_eq!(d.reaping_frequency, Some(Duration::from_secs(20)));
    assert_eq!(d.idle_timeout, Some(Duration::from_secs(300)));
    assert_eq!((d.max_threads(), d.max_queue()), (5, 20));
}

#[test]
fn max_connections_forms() {
    assert_eq!(s(&[("pool", Some("6"))]).max_connections, Some(6));
    assert_eq!(s(&[("max_connections", None)]).max_connections, None);
    assert_eq!(s(&[("max_connections", Some("-1"))]).max_connections, None);
    assert_eq!(
        s(&[("max_connections", Some("0"))]).max_connections,
        Some(0)
    );
    assert_eq!(
        s(&[("max_connections", Some("10"))]).max_connections,
        Some(10)
    );
    assert_eq!(s(&[("max_connections", None)]).max_threads(), 5);
    assert_eq!(s(&[("max_connections", Some("1"))]).max_queue(), 4);
    assert_eq!(
        s(&[("pool", Some("6")), ("max_connections", Some("6"))]).max_connections,
        Some(6)
    );
}

#[test]
fn ambiguous_pool_keys_are_errors() {
    for pairs in [
        &[("pool", Some("6")), ("max_connections", Some("10"))][..],
        &[("pool", Some("6")), ("min_connections", Some("2"))][..],
    ] {
        assert!(
            matches!(PoolSettings::from_pairs(pairs), Err(Error::Configuration(m)) if m.contains("Ambiguous"))
        );
    }
    assert!(PoolSettings::from_pairs(&[("max_age", Some("soon"))]).is_err());
}

/// Rails `(max_connections || 5).clamp(0, 5)`: a large pool does not run as many asynchronous queries.
#[test]
fn threads_follow_the_connections_up_to_five() {
    let threads = |pairs: Pairs<'_>| s(pairs).max_threads();
    assert_eq!(threads(&[("max_connections", Some("10"))]), 5);
    assert_eq!(threads(&[("max_connections", Some("3"))]), 3);
    assert_eq!(threads(&[("max_connections", Some("-1"))]), 5);
    assert_eq!(
        threads(&[("max_connections", Some("10")), ("max_threads", Some("8"))]),
        8
    );
    assert_eq!(threads(&[("max_threads", Some("0"))]), 0);
    assert_eq!(s(&[("max_connections", Some("10"))]).max_queue(), 20);
}

/// Zero and less turn a limit off; they do not make every connection too old, nor the reaper run without a pause.
#[test]
fn zero_is_no_limit() {
    for none in ["0", "-1"] {
        let settings = s(&[
            ("max_age", Some(none)),
            ("idle_timeout", Some(none)),
            ("keepalive", Some(none)),
        ]);
        assert_eq!(settings.max_age, None);
        assert_eq!(settings.idle_timeout, None);
        assert_eq!(settings.keepalive, None);
        assert_eq!(settings.reaping_frequency, Some(Duration::from_secs(20)));
    }
    let settings = s(&[("max_age", Some("7"))]);
    assert_eq!(settings.reaping_frequency, Some(Duration::from_secs(7)));
    assert_eq!(
        s(&[("keepalive", Some("true"))]).keepalive,
        s(&[]).keepalive
    );
}

#[test]
fn timing_keys() {
    assert_eq!(
        s(&[("max_age", Some("500"))]).max_age,
        Some(Duration::from_secs(500))
    );
    assert_eq!(s(&[("max_age", None)]).max_age, None);
    assert_eq!(
        s(&[("keepalive", None)]).keepalive,
        Some(Duration::from_secs(600))
    );
    assert_eq!(
        s(&[("keepalive", Some("500"))]).keepalive,
        Some(Duration::from_secs(500))
    );
    assert_eq!(s(&[("keepalive", Some("false"))]).keepalive, None);
    assert_eq!(s(&[("keepalive", Some("0"))]).keepalive, None);
    assert_eq!(
        s(&[("keepalive", Some("15"))]).reaping_frequency,
        Some(Duration::from_secs(15))
    );
    assert_eq!(
        s(&[("checkout_timeout", None)]).checkout_timeout,
        Duration::from_secs(5)
    );
    assert_eq!(
        s(&[("checkout_timeout", Some("0"))]).checkout_timeout,
        Duration::ZERO
    );
    assert_eq!(s(&[("reaping_frequency", None)]).reaping_frequency, None);
    assert_eq!(
        s(&[("reaping_frequency", Some("0"))]).reaping_frequency,
        Some(Duration::ZERO)
    );
    assert_eq!(s(&[("idle_timeout", None)]).idle_timeout, None);
    assert_eq!(
        s(&[("idle_timeout", Some("1"))]).idle_timeout,
        Some(Duration::from_secs(1))
    );
    assert_eq!(s(&[("idle_timeout", Some("0"))]).idle_timeout, None);
    assert_eq!(s(&[("min_connections", None)]).min_connections, 0);
    assert_eq!(s(&[("min_connections", Some("5"))]).min_connections, 5);
}

async fn connect_and_query(url: &str) {
    let settings = s(&[
        ("max_connections", Some("2")),
        ("checkout_timeout", Some("3")),
        ("max_age", Some("60")),
    ]);
    let db = Db::connect_with(settings.apply(ConnectOptions::new(url)))
        .await
        .unwrap();
    assert_eq!(
        raw::query::<(i64,)>("SELECT 1")
            .one()
            .on(&db)
            .await
            .unwrap()
            .0,
        1
    );
}

#[tokio::test]
async fn applied_to_a_sqlite_connection() {
    connect_and_query("sqlite::memory:").await;
}

#[tokio::test]
async fn applied_to_a_postgres_connection() {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("ORM_PG_URL is not set; the Postgres run is skipped");
        return;
    };
    connect_and_query(&url).await;
}
