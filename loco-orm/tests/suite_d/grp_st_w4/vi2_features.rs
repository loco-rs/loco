//! `#[column(precision = n)]` and the attributes API (`Attr`, `#[column(initial = f)]`).
//! SQLite always, Postgres when `ORM_PG_URL` is set. `docs/guide/querying.md` §146 is
//! `guide_precision` and `guide_attributes`.

// Tests fail by panicking.
#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines
)]

use chrono::{NaiveDate, Timelike};
use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::types::{Attr, DateTimeAttr, FloatAttr, IntegerAttr, StringAttr};

const fn five_hundred() -> Attr<IntegerAttr<f64>> {
    Attr(500)
}

fn untitled() -> String {
    "untitled".to_owned()
}

/// `t.datetime :starts_at, precision: 3`; `attribute :score, :integer, default: 500`.
#[model(table_name = "vi2_events")]
pub struct Event {
    pub id: Id<Event>,
    #[column(precision = 3)]
    pub starts_at: Option<NaiveDateTime>,
    #[column(initial = untitled)]
    pub title: Option<String>,
    #[column(initial = five_hundred)]
    pub score: Option<Attr<IntegerAttr<f64>>>,
    pub ratio: Option<Attr<FloatAttr>>,
    pub label: Option<Attr<StringAttr<5>>>,
    #[transient]
    pub note: Option<Attr<StringAttr<5>>>,
}

fn nanos(n: u32) -> NaiveDateTime {
    NaiveDate::from_ymd_opt(2024, 3, 5)
        .and_then(|d| d.and_hms_nano_opt(10, 20, 30, n))
        .expect("a valid time")
}

/// docs/guide/querying.md §146 (precision).
fn guide_precision() {
    let event = Event::new().set(Event::starts_at, nanos(123_456_789));
    assert_eq!(
        event.attribute(Event::starts_at).map(|t| t.nanosecond()),
        Some(123_000_000)
    );
}

/// docs/guide/querying.md §146 (attributes).
fn guide_attributes() {
    let event = Event::new();
    assert_eq!(event.attribute(Event::title), Some("untitled".to_owned()));
    assert_eq!(event.attribute(Event::score).map(|s| s.0), Some(500));
    let event = Event::new().set(
        Event::score,
        Attr::<IntegerAttr<f64>>::cast("1.9")
            .expect("cast")
            .expect("not nil"),
    );
    assert_eq!(event.attribute(Event::score).map(|s| s.0), Some(1));
    let event = Event::new().set(
        Event::ratio,
        Attr::<FloatAttr>::cast("1.9")
            .expect("cast")
            .expect("not nil"),
    );
    assert_eq!(event.attribute(Event::ratio).map(|s| s.0), Some(1.9));
    assert_eq!(Attr::<StringAttr<5>>::limit(), Some(5));
    let defaults = Event::column_defaults();
    assert!(defaults.iter().any(|(name, _)| *name == "title"));
}

/// docs/guide/querying.md §146 (casts).
fn guide_casts() {
    // Integer: floats truncate, NaN and infinity are nil (Rails rescues `FloatDomainError`).
    assert_eq!(Attr::<IntegerAttr<f64>>::cast(f64::NAN).unwrap(), None);
    assert_eq!(Attr::<IntegerAttr<f64>>::cast(f64::INFINITY).unwrap(), None);
    assert_eq!(
        Attr::<IntegerAttr<f64>>::cast(2.9).unwrap().map(|a| a.0),
        Some(2)
    );
    // String: a float prints as Ruby prints it.
    let text = |f: f64| Attr::<StringAttr<50>>::cast(f).unwrap().map(|a| a.0);
    assert_eq!(text(1.0).as_deref(), Some("1.0"));
    assert_eq!(text(1.5).as_deref(), Some("1.5"));
    assert_eq!(text(1e16).as_deref(), Some("1.0e+16"));
    assert_eq!(text(0.00001).as_deref(), Some("1.0e-05"));
    // DateTime: text is read, a date is midnight, junk is nil.
    let at = |input: &str| Attr::<DateTimeAttr<3>>::cast(input).unwrap().map(|a| a.0);
    assert_eq!(
        at("2020-01-01 10:00:00"),
        NaiveDate::from_ymd_opt(2020, 1, 1).and_then(|d| d.and_hms_opt(10, 0, 0))
    );
    assert_eq!(
        at("2020-01-01T10:00:00.123456"),
        NaiveDate::from_ymd_opt(2020, 1, 1).and_then(|d| d.and_hms_micro_opt(10, 0, 0, 123_000))
    );
    assert_eq!(at("not a time"), None);
    let day = NaiveDate::from_ymd_opt(2020, 1, 2).unwrap();
    assert_eq!(
        Attr::<DateTimeAttr<3>>::cast(day).unwrap().map(|a| a.0),
        day.and_hms_opt(0, 0, 0)
    );
    // Names: the columns, then the attributes no column backs.
    assert_eq!(
        Event::attribute_names(),
        [
            "id",
            "starts_at",
            "title",
            "score",
            "ratio",
            "label",
            "note"
        ]
    );
    // A transient typed by an attribute type casts too.
    let event = Event::new().set(
        Event::note,
        Attr::<StringAttr<5>>::cast(12).unwrap().unwrap(),
    );
    assert_eq!(
        event.attribute(Event::note).map(|a| a.0).as_deref(),
        Some("12")
    );
}

async fn every_check(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    guide_precision();
    guide_attributes();
    guide_casts();
    let saved = Event::new()
        .set(Event::starts_at, nanos(123_456_789))
        .create()
        .on(db)
        .await?;
    let found = Event::find(saved.id).on(db).await?;
    assert_eq!(found.starts_at.map(|t| t.nanosecond()), Some(123_000_000));
    assert_eq!(found.title.as_deref(), Some("untitled"));
    assert_eq!(found.score.map(|s| s.0), Some(500));
    Ok(())
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    every_check(
        &db,
        &["CREATE TABLE vi2_events (id INTEGER PRIMARY KEY AUTOINCREMENT, starts_at TEXT, title TEXT, score REAL, ratio REAL, label TEXT)"],
    )
    .await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("vi2_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    every_check(
        &db,
        &[
            "DROP TABLE IF EXISTS vi2_events",
            "CREATE TABLE vi2_events (id bigserial PRIMARY KEY, starts_at timestamp(3), title text, score double precision, ratio double precision, label text)",
        ],
    )
    .await?;
    raw::execute("DROP TABLE vi2_events").run().on(&db).await?;
    Ok(())
}
