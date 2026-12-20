//! KPI 12 (D932): the column types of the maturity space, each written and read back through
//! the typed API in the pool, a transaction, a savepoint and on a one-connection pool, on both
//! dialects (PostgreSQL when `ORM_PG_URL` is set): integers of every width, floats, bool,
//! strings, bytes, date, time, instant, decimal, uuid, json, enum, arrays (PostgreSQL), and a
//! nullable form of each, with edge values.

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use super::scratch;
use loco_orm::prelude::*;
use loco_orm::{raw, ConnectOptions, Date, Decimal, Time, Timestamp, Uuid};

#[db_enum(native = "kt_mood")]
pub enum Mood {
    Sad,
    Happy,
}

#[model(table_name = "kt_rows")]
pub struct Row {
    pub id: Id<Row>,
    pub small: i16,
    pub medium: i32,
    pub big: i64,
    pub single: f32,
    pub double: f64,
    pub flag: bool,
    pub name: String,
    pub body: String,
    pub blob: Vec<u8>,
    pub day: Date,
    pub clock: Time,
    pub at: Timestamp,
    pub price: Decimal,
    pub token: Uuid,
    pub doc: serde_json::Value,
    pub mood: Mood,
    pub maybe_small: Option<i16>,
    pub maybe_name: Option<String>,
    pub maybe_blob: Option<Vec<u8>>,
    pub maybe_at: Option<Timestamp>,
    pub maybe_price: Option<Decimal>,
}

const SQLITE_DDL: &str = "CREATE TABLE kt_rows (id INTEGER PRIMARY KEY AUTOINCREMENT, \
    small INTEGER NOT NULL, medium INTEGER NOT NULL, big INTEGER NOT NULL, single REAL NOT NULL, \
    double REAL NOT NULL, flag INTEGER NOT NULL, name TEXT NOT NULL, body TEXT NOT NULL, \
    blob BLOB NOT NULL, day TEXT NOT NULL, clock TEXT NOT NULL, at TEXT NOT NULL, \
    price TEXT NOT NULL, token TEXT NOT NULL, doc TEXT NOT NULL, \
    mood TEXT NOT NULL CHECK (mood IN ('sad', 'happy')), maybe_small INTEGER, maybe_name TEXT, \
    maybe_blob BLOB, maybe_at TEXT, maybe_price TEXT)";
const PG_DDL: [&str; 3] = [
    "CREATE TYPE kt_mood AS ENUM ('sad', 'happy')",
    "CREATE TABLE kt_rows (id bigserial PRIMARY KEY, small smallint NOT NULL, \
    medium integer NOT NULL, big bigint NOT NULL, single real NOT NULL, \
    double double precision NOT NULL, flag boolean NOT NULL, name varchar(100) NOT NULL, \
    body text NOT NULL, blob bytea NOT NULL, day date NOT NULL, clock time NOT NULL, \
    at timestamptz NOT NULL, price numeric(20, 6) NOT NULL, token uuid NOT NULL, \
    doc jsonb NOT NULL, mood kt_mood NOT NULL, maybe_small smallint, maybe_name text, \
    maybe_blob bytea, maybe_at timestamptz, maybe_price numeric(20, 6))",
    "CREATE TABLE kt_arrs (id bigserial PRIMARY KEY, tags text[] NOT NULL, scores integer[] NOT NULL, \
    marks bigint[], moods kt_mood[] NOT NULL)",
];

const fn when(secs: i64, micros: u32) -> Timestamp {
    Timestamp::from_timestamp(secs, micros * 1000).unwrap()
}

async fn battery(ex: &impl Writes<Row>) -> Result<()> {
    let token = Uuid::from_u128(0x0123_4567_89ab_cdef_0123_4567_89ab_cdef);
    let at = when(1_700_000_000, 123_456);
    let day = Date::from_ymd_opt(2024, 2, 29).unwrap();
    let clock = Time::from_hms_micro_opt(23, 59, 58, 999_999).unwrap();
    let price = Decimal::new(123_456_789_012, 6); // 123456.789012
    let doc = serde_json::json!({"a": [1, 2, {"b": null}], "s": "x\u{e9}\"", "n": 1.5});
    let full = Row::new()
        .set(Row::small, i16::MIN)
        .set(Row::medium, i32::MAX)
        .set(Row::big, i64::MIN)
        .set(Row::single, 0.5)
        .set(Row::double, -1.0e-300)
        .set(Row::flag, true)
        .set(Row::name, "na\u{ef}ve \u{1f600}")
        .set(Row::body, "line1\nline2\t'quoted' \"double\" \\ ")
        .set(Row::blob, vec![0, 1, 2, 255, 0])
        .set(Row::day, day)
        .set(Row::clock, clock)
        .set(Row::at, at)
        .set(Row::price, price)
        .set(Row::token, token)
        .set(Row::doc, doc.clone())
        .set(Row::mood, Mood::Happy)
        .set(Row::maybe_small, Some(7))
        .set(Row::maybe_name, Some("m".into()))
        .set(Row::maybe_blob, Some(vec![]))
        .set(Row::maybe_at, Some(at))
        .set(Row::maybe_price, Some(Decimal::new(-1, 6)))
        .create()
        .on(ex)
        .await?;
    let r = Row::find(full.id).on(ex).await?;
    // type.i16, i32, i64, f32, f64, bool, string, text
    assert_eq!((r.small, r.medium, r.big), (i16::MIN, i32::MAX, i64::MIN));
    assert_eq!((r.single, r.double), (0.5, -1.0e-300));
    assert!(r.flag);
    assert_eq!(r.name, "na\u{ef}ve \u{1f600}");
    assert_eq!(r.body, "line1\nline2\t'quoted' \"double\" \\ ");
    // type.bytes, date, time, datetime, decimal, uuid, json, enum
    assert_eq!(r.blob, [0, 1, 2, 255, 0]);
    assert_eq!((r.day, r.clock, r.at), (day, clock, at));
    assert_eq!(r.price, price);
    assert_eq!(r.token, token);
    assert_eq!(r.doc, doc);
    assert_eq!(r.mood, Mood::Happy);
    // type.option, present
    assert_eq!(r.maybe_small, Some(7));
    assert_eq!(r.maybe_name.as_deref(), Some("m"));
    assert_eq!(r.maybe_blob, Some(vec![]));
    assert_eq!(r.maybe_at, Some(at));
    assert_eq!(r.maybe_price, Some(Decimal::new(-1, 6)));
    // type.id: a typed key finds, filters and orders
    assert_eq!(Row::filter(Row::id.eq(full.id)).count().on(ex).await?, 1);

    // the other end: maxima, minima and absent options
    let low = Row::new()
        .set(Row::small, i16::MAX)
        .set(Row::medium, i32::MIN)
        .set(Row::big, i64::MAX)
        .set(Row::single, -0.0)
        .set(Row::double, f64::MAX)
        .set(Row::flag, false)
        .set(Row::name, "")
        .set(Row::body, "")
        .set(Row::blob, vec![])
        .set(Row::day, Date::from_ymd_opt(1, 1, 1).unwrap())
        .set(Row::clock, Time::from_hms_opt(0, 0, 0).unwrap())
        .set(Row::at, when(0, 0))
        .set(Row::price, Decimal::new(0, 6))
        .set(Row::token, Uuid::nil())
        .set(Row::doc, serde_json::json!(null))
        .set(Row::mood, Mood::Sad)
        .create()
        .on(ex)
        .await?;
    let r = Row::find(low.id).on(ex).await?;
    assert_eq!((r.small, r.medium, r.big), (i16::MAX, i32::MIN, i64::MAX));
    assert_eq!(r.double, f64::MAX);
    assert!(!r.flag && r.name.is_empty() && r.body.is_empty() && r.blob.is_empty());
    assert_eq!(r.day, Date::from_ymd_opt(1, 1, 1).unwrap());
    assert_eq!(r.at, when(0, 0));
    assert_eq!(r.price, Decimal::new(0, 6));
    assert_eq!(r.token, Uuid::nil());
    assert_eq!(r.doc, serde_json::json!(null));
    assert_eq!(r.mood, Mood::Sad);
    assert_eq!(
        (
            r.maybe_small,
            r.maybe_name,
            r.maybe_blob,
            r.maybe_at,
            r.maybe_price
        ),
        (None, None, None, None, None)
    );
    // equality filters on the typed values
    assert_eq!(Row::filter(Row::token.eq(token)).count().on(ex).await?, 1);
    assert_eq!(Row::filter(Row::price.eq(price)).count().on(ex).await?, 1);
    assert_eq!(Row::filter(Row::at.eq(at)).count().on(ex).await?, 1);
    assert_eq!(
        Row::filter(Row::mood.eq(Mood::Sad)).count().on(ex).await?,
        1
    );
    assert_eq!(
        Row::filter(Row::mood.ne(Mood::Sad)).count().on(ex).await?,
        1
    );
    assert_eq!(
        Row::filter(!Row::mood.eq(Mood::Sad)).count().on(ex).await?,
        1
    );
    assert_eq!(
        Row::filter(Row::mood.in_list([Mood::Sad, Mood::Happy]))
            .count()
            .on(ex)
            .await?,
        2
    );
    assert_eq!(Row::filter(Row::day.eq(day)).count().on(ex).await?, 1);
    Ok(())
}

#[model(table_name = "kt_arrs")]
pub struct Arr {
    pub id: Id<Arr>,
    pub tags: Vec<String>,
    pub scores: Vec<i32>,
    pub marks: Option<Vec<i64>>,
    pub moods: Vec<Mood>,
}

/// type.array: PostgreSQL only.
async fn arrays(ex: &impl Writes<Arr>) -> Result<()> {
    let a = Arr::new()
        .set(Arr::tags, vec!["a".into(), "b,c".into(), String::new()])
        .set(Arr::scores, vec![1, -2, i32::MAX])
        .set(Arr::marks, Some(vec![i64::MIN, 0]))
        .set(Arr::moods, vec![Mood::Happy, Mood::Sad])
        .create()
        .on(ex)
        .await?;
    let b = Arr::new()
        .set(Arr::tags, Vec::<String>::new())
        .set(Arr::scores, vec![])
        .set(Arr::marks, None)
        .set(Arr::moods, vec![])
        .create()
        .on(ex)
        .await?;
    let ra = Arr::find(a.id).on(ex).await?;
    assert_eq!(ra.tags, vec!["a".to_string(), "b,c".into(), String::new()]);
    assert_eq!(ra.scores, vec![1, -2, i32::MAX]);
    assert_eq!(ra.marks, Some(vec![i64::MIN, 0]));
    assert_eq!(ra.moods, vec![Mood::Happy, Mood::Sad]);
    let rb = Arr::find(b.id).on(ex).await?;
    assert!(rb.tags.is_empty() && rb.scores.is_empty() && rb.moods.is_empty());
    assert_eq!(rb.marks, None);
    Ok(())
}

async fn each_db(
    name: &str,
    opts: impl Fn(ConnectOptions) -> ConnectOptions,
) -> scratch::Held<Vec<(&'static str, Db)>> {
    let mut out = Vec::new();
    let dir = scratch::path(format!("kpi12t_{name}_{}.db", std::process::id()));
    let _ = std::fs::remove_file(&dir);
    let url = format!("sqlite://{}?mode=rwc", dir.display());
    let db = Db::connect_with(opts(ConnectOptions::new(&url)))
        .await
        .unwrap();
    raw::execute(SQLITE_DDL).run().on(&db).await.unwrap();
    out.push(("sqlite", db));
    if let Ok(pg_url) = crate::common::pg_server_url() {
        let admin = Db::connect(&pg_url).await.unwrap();
        let schema = format!("kt_{name}");
        for sql in [
            format!("DROP SCHEMA IF EXISTS {schema} CASCADE"),
            format!("CREATE SCHEMA {schema}"),
        ] {
            raw::execute(&sql).run().on(&admin).await.unwrap();
        }
        let o = opts(
            ConnectOptions::new(&pg_url)
                .session_variable("search_path", loco_orm::SessionValue::Text(schema)),
        );
        let db = Db::connect_with(o).await.unwrap();
        for sql in PG_DDL {
            raw::execute(sql).run().on(&db).await.unwrap();
        }
        out.push(("postgres", db));
    }
    scratch::Held::new(out, [dir])
}

#[tokio::test]
async fn t_pool() {
    for (_, db) in each_db("pool", |o| o).await {
        battery(&db).await.unwrap();
    }
}
#[tokio::test]
async fn t_tx() {
    for (_, db) in each_db("tx", |o| o).await {
        db.transaction(async |t| -> Result<()> { battery(t).await })
            .await
            .unwrap();
    }
}
#[tokio::test]
async fn t_savepoint() {
    for (_, db) in each_db("sp", |o| o).await {
        db.transaction(async |t| -> Result<()> {
            t.transaction(async |s| -> Result<()> { battery(s).await })
                .await
        })
        .await
        .unwrap();
    }
}
#[tokio::test]
async fn t_pool_size_1() {
    for (_, db) in each_db("p1", |o| o.max_connections(1)).await {
        battery(&db).await.unwrap();
    }
}

#[tokio::test]
async fn t_array_pg() {
    for (d, db) in each_db("arr", |o| o).await {
        if d != "postgres" {
            continue;
        }
        arrays(&db).await.unwrap();
        db.transaction(async |t| -> Result<()> { arrays(t).await })
            .await
            .unwrap();
    }
}
