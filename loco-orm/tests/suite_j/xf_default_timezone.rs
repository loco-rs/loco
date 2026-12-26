//! `ConnectOptions::default_timezone(DefaultTimezone::Local)`, per connection: SQLite writes
//! and reads `timestamp` text as local wall time (the process zone, here `America/New_York`), a literal written
//! into the SQL is local wall time, PostgreSQL keeps the server's session `TimeZone` instead of forcing UTC.
//! `Timestamp` stays a UTC instant in Rust. The default is UTC. SQLite always, PostgreSQL when `ORM_PG_URL`
//! is set.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::sync::{Arc, Mutex, Once};

use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::NewRow as _;
use loco_orm::{ConnectOptions, Db, DefaultTimezone, Dialect};

#[model(table_name = "xfz_events")]
pub struct Ev {
    pub id: Id<Ev>,
    pub at: Timestamp,
}

static ZONE: Once = Once::new();

/// The process zone for every test of this file (before any local time is read).
fn zone() {
    ZONE.call_once(|| {
        // SAFETY: set once, before the tests read a local time; nothing else here touches the environment.
        unsafe { std::env::set_var("TZ", "America/New_York") };
    });
}

fn at(text: &str) -> Timestamp {
    text.parse().unwrap()
}

/// One-connection sessions: SQLite in memory, then PostgreSQL in its own schema, with `build` applied.
async fn sessions(name: &str, build: impl Fn(ConnectOptions) -> ConnectOptions) -> Vec<Db> {
    zone();
    let mut out = vec![Db::connect_with(build(
        ConnectOptions::new("sqlite::memory:").max_connections(1),
    ))
    .await
    .unwrap()];
    if let Ok(url) = crate::common::pg_server_url() {
        let admin = Db::connect(&url).await.unwrap();
        raw::execute(&format!("DROP SCHEMA IF EXISTS {name} CASCADE"))
            .run()
            .on(&admin)
            .await
            .unwrap();
        raw::execute(&format!("CREATE SCHEMA {name}"))
            .run()
            .on(&admin)
            .await
            .unwrap();
        admin.close().await;
        let sep = if url.contains('?') { '&' } else { '?' };
        out.push(
            Db::connect_with(build(
                ConnectOptions::new(format!("{url}{sep}options=-c%20search_path%3D{name}"))
                    .max_connections(1),
            ))
            .await
            .unwrap(),
        );
    }
    for db in &out {
        let (pk, ts) = match db.dialect() {
            Dialect::Sqlite => ("INTEGER PRIMARY KEY AUTOINCREMENT", "TEXT"),
            _ => ("bigserial PRIMARY KEY", "timestamptz"),
        };
        raw::execute(&format!(
            "CREATE TABLE xfz_events (id {pk}, at {ts} NOT NULL)"
        ))
        .run()
        .on(db)
        .await
        .unwrap();
    }
    out
}

async fn stored_text(db: &Db) -> Vec<String> {
    let sql = match db.dialect() {
        Dialect::Sqlite => "SELECT at FROM xfz_events ORDER BY id",
        _ => "SELECT to_char(at AT TIME ZONE 'America/New_York', 'YYYY-MM-DD HH24:MI:SS') FROM xfz_events ORDER BY id",
    };
    raw::query::<(String,)>(sql)
        .all()
        .on(db)
        .await
        .unwrap()
        .into_iter()
        .map(|(s,)| s)
        .collect()
}

#[tokio::test]
async fn the_default_is_utc_and_the_option_reads_back() {
    for db in sessions("xf_tz_default", |o| o).await {
        assert_eq!(db.default_timezone(), DefaultTimezone::Utc);
        Ev::new()
            .set(Ev::at, at("2026-01-15T12:00:00Z"))
            .create()
            .on(&db)
            .await
            .unwrap();
        if db.dialect() == Dialect::Sqlite {
            assert_eq!(stored_text(&db).await, ["2026-01-15 12:00:00"]);
        }
    }
    for db in sessions("xf_tz_local_opt", |o| {
        o.default_timezone(DefaultTimezone::Local)
    })
    .await
    {
        assert_eq!(db.default_timezone(), DefaultTimezone::Local);
    }
}

/// A winter instant (UTC-5) and a summer one (UTC-4) are written as local wall time and come back as the
/// same instants; a transaction inherits the setting.
#[tokio::test]
async fn sqlite_writes_and_reads_local_wall_time() {
    for db in sessions("xf_tz_bind", |o| o.default_timezone(DefaultTimezone::Local)).await {
        let winter = Ev::new()
            .set(Ev::at, at("2026-01-15T12:00:00Z"))
            .create()
            .on(&db)
            .await
            .unwrap();
        let summer = Ev::new()
            .set(Ev::at, at("2026-07-15T12:00:00.250000Z"))
            .create()
            .on(&db)
            .await
            .unwrap();
        let in_tx = db
            .transaction(async |tx| {
                Ev::new()
                    .set(Ev::at, at("2026-01-15T18:30:00Z"))
                    .create()
                    .on(tx)
                    .await
            })
            .await
            .unwrap();
        if db.dialect() == Dialect::Sqlite {
            assert_eq!(
                stored_text(&db).await,
                [
                    "2026-01-15 07:00:00",
                    "2026-07-15 08:00:00.250000",
                    "2026-01-15 13:30:00"
                ]
            );
        }
        for (written, id) in [
            (winter, "2026-01-15T12:00:00Z"),
            (summer, "2026-07-15T12:00:00.250000Z"),
            (in_tx, "2026-01-15T18:30:00Z"),
        ] {
            assert_eq!(Ev::find(written.id).on(&db).await.unwrap().at, at(id));
        }
    }
}

/// Wall time written by hand reads as the process zone: the clocks going forward (a time that does not
/// exist) and back (one that happens twice), and an offset in the text keeps its meaning.
#[tokio::test]
async fn sqlite_decodes_wall_time_with_dst_edges() {
    for db in sessions("xf_tz_decode", |o| {
        o.default_timezone(DefaultTimezone::Local)
    })
    .await
    {
        if db.dialect() != Dialect::Sqlite {
            continue;
        }
        for text in [
            "2026-01-15 07:00:00.000000",
            "2026-07-15 08:00:00.000000",
            "2026-03-08 02:30:00.000000",
            "2026-11-01 01:30:00.000000",
            "2026-01-15T07:00:00-05:00",
        ] {
            raw::execute(&format!("INSERT INTO xfz_events (at) VALUES ('{text}')"))
                .run()
                .on(&db)
                .await
                .unwrap();
        }
        let rows = Ev::query().order(Ev::id).all().on(&db).await.unwrap();
        let got: Vec<Timestamp> = rows.iter().map(|r| r.at).collect();
        assert_eq!(
            got,
            [
                at("2026-01-15T12:00:00Z"),
                at("2026-07-15T12:00:00Z"),
                // 02:30 does not exist on 2026-03-08: read with the offset before the change (EST), 03:30 EDT.
                at("2026-03-08T07:30:00Z"),
                // 01:30 happens twice on 2026-11-01: Ruby's `Time.local` (Rails) reads the later one (EST).
                at("2026-11-01T06:30:00Z"),
                at("2026-01-15T12:00:00Z"),
            ]
        );
    }
}

/// With prepared statements off the value is written into the SQL: as local wall time under `Local`, UTC otherwise.
#[tokio::test]
async fn an_inlined_literal_is_local_wall_time() {
    for (zone_opt, expected) in [
        (DefaultTimezone::Local, "2026-01-15 07:00:00"),
        (DefaultTimezone::Utc, "2026-01-15 12:00:00"),
    ] {
        for db in sessions("xf_tz_literal", |o| {
            o.default_timezone(zone_opt).prepared_statements(false)
        })
        .await
        {
            let seen = Arc::new(Mutex::new(Vec::<String>::new()));
            let sink = Arc::clone(&seen);
            db.on_statement(move |e| sink.lock().unwrap().push(e.sql().to_owned()));
            let _ = Ev::filter(Ev::at.eq(at("2026-01-15T12:00:00Z")))
                .all()
                .on(&db)
                .await
                .unwrap();
            let ran = seen.lock().unwrap().last().cloned().unwrap();
            assert!(ran.contains(&format!("'{expected}")), "{zone_opt:?}: {ran}");
        }
    }
}

/// PostgreSQL: `Utc` sets the session zone to UTC; `Local` to the process zone.
#[tokio::test]
async fn postgres_session_zone_follows_the_option() {
    for (zone_opt, expected) in [
        (DefaultTimezone::Utc, "UTC"),
        (DefaultTimezone::Local, "America/New_York"),
    ] {
        for db in sessions("xf_tz_session", |o| o.default_timezone(zone_opt)).await {
            if db.dialect() != Dialect::Postgres {
                continue;
            }
            let (zone,): (String,) = raw::query("VALUES ((SELECT current_setting('TimeZone')))")
                .one()
                .on(&db)
                .await
                .unwrap();
            assert_eq!(zone, expected, "{zone_opt:?}");
            // The instants are the same either way: a timestamptz round trip.
            let made = Ev::new()
                .set(Ev::at, at("2026-07-15T12:00:00Z"))
                .create()
                .on(&db)
                .await
                .unwrap();
            assert_eq!(
                Ev::find(made.id).on(&db).await.unwrap().at,
                at("2026-07-15T12:00:00Z")
            );
        }
    }
}

#[model(table_name = "xfz_defaults")]
pub struct Dated {
    pub id: Id<Dated>,
    pub day: Option<loco_orm::prelude::Date>,
    pub wall: Option<Timestamp>,
    pub naive: Option<NaiveDateTime>,
    pub instant: Option<Timestamp>,
    pub loose: Option<loco_orm::pg::Infinitable<Timestamp>>,
}

/// Rails `base_test.rb` `test_default_in_local_time`, `test_default_in_utc` and `test_switching_default_time_zone`: a
/// default without an offset is a wall time in the pool's zone, one with an offset names its own instant.
#[tokio::test]
async fn a_new_record_reads_a_default_in_the_pools_zone() {
    for (name, setting, wall) in [
        (
            "xf_tz_new_utc",
            DefaultTimezone::Utc,
            "2004-01-01T00:00:00Z",
        ),
        (
            "xf_tz_new_local",
            DefaultTimezone::Local,
            "2004-01-01T05:00:00Z",
        ),
    ] {
        for db in sessions(name, |o| o.default_timezone(setting)).await {
            let (pk, tz) = match db.dialect() {
                Dialect::Sqlite => ("INTEGER PRIMARY KEY", "datetime"),
                _ => ("bigserial PRIMARY KEY", "timestamptz"),
            };
            raw::execute(&format!(
                "CREATE TABLE xfz_defaults (id {pk}, day date DEFAULT '2004-01-01', \
                 wall timestamp DEFAULT '2004-01-01 00:00:00', naive timestamp DEFAULT '2004-01-01 00:00:00', \
                 instant {tz} DEFAULT '2004-01-01 00:00:00-08:00', loose timestamp DEFAULT '2004-01-01 00:00:00')"
            ))
            .run()
            .on(&db)
            .await
            .unwrap();
            let draft = Dated::new().unsaved(&db).await.unwrap();
            let midnight = Date::from_ymd_opt(2004, 1, 1).unwrap();
            assert_eq!(draft.get(Dated::day), Some(midnight));
            assert_eq!(draft.get(Dated::wall), Some(at(wall)));
            assert_eq!(draft.get(Dated::naive), midnight.and_hms_opt(0, 0, 0));
            assert_eq!(draft.get(Dated::instant), Some(at("2004-01-01T08:00:00Z")));
            if db.dialect() != Dialect::Sqlite {
                assert_eq!(draft.get(Dated::loose), Some(at(wall).into()));
            }
        }
    }
}
