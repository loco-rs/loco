//! Unit VI (D266): `#[column(precision = n)]` and the attributes API (`Attr`, `#[column(initial = f)]`).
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
use loco_orm::types::{Attr, FloatAttr, IntegerAttr, StringAttr};

fn five_hundred() -> Attr<IntegerAttr<f64>> {
    Attr(500)
}

fn untitled() -> String {
    "untitled".to_owned()
}

/// `t.datetime :starts_at, precision: 3`; `attribute :score, :integer, default: 500`.
#[model(table = "vi2_events")]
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
}

fn nanos(n: u32) -> NaiveDateTime {
    NaiveDate::from_ymd_opt(2024, 3, 5)
        .and_then(|d| d.and_hms_nano_opt(10, 20, 30, n))
        .expect("a valid time")
}

/// docs/guide/querying.md §146 (precision).
fn guide_precision() {
    let event = Event::new().starts_at(nanos(123_456_789));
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
    let event = Event::new().score(Attr::<IntegerAttr<f64>>::cast("1.9").unwrap());
    assert_eq!(event.attribute(Event::score).map(|s| s.0), Some(1));
    let event = Event::new().ratio(Attr::<FloatAttr>::cast("1.9").unwrap());
    assert_eq!(event.attribute(Event::ratio).map(|s| s.0), Some(1.9));
    assert_eq!(Attr::<StringAttr<5>>::limit(), Some(5));
    let defaults = Event::column_defaults();
    assert!(defaults.iter().any(|(name, _)| *name == "title"));
}

async fn every_check(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run(db).await?;
    }
    guide_precision();
    guide_attributes();
    let saved = Event::new()
        .starts_at(nanos(123_456_789))
        .create(db)
        .await?;
    let found = Event::find(saved.id, db).await?;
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
    let Ok(url) = std::env::var("ORM_PG_URL") else {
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
    raw::execute("DROP TABLE vi2_events").run(&db).await?;
    Ok(())
}
