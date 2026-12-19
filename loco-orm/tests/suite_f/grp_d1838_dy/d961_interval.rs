//! `interval` columns (D961): the three-part `PgInterval` round-trips, orders and refuses SQLite.

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::pg::PgInterval;
use loco_orm::prelude::*;
use loco_orm::raw;

#[model(table_name = "d961_spans")]
pub struct Span {
    pub id: Id<Span>,
    pub label: String,
    pub len: Option<PgInterval>,
}

#[tokio::test]
async fn sqlite_refuses() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    raw::execute(
        "CREATE TABLE d961_spans (id INTEGER PRIMARY KEY AUTOINCREMENT, label TEXT, len TEXT)",
    )
    .run()
    .on(&db)
    .await?;
    let err = Span::new()
        .set(Span::label, "x")
        .set(Span::len, PgInterval::days(1))
        .create()
        .on(&db)
        .await
        .unwrap_err();
    assert!(matches!(err, Error::Unsupported { .. }), "{err:?}");
    Ok(())
}

#[tokio::test]
async fn interval_round_trip_and_order() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("d961_interval: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    raw::execute("DROP TABLE IF EXISTS d961_spans")
        .run()
        .on(&db)
        .await?;
    raw::execute(
        "CREATE TABLE d961_spans (id bigserial PRIMARY KEY, label text NOT NULL, len interval)",
    )
    .run()
    .on(&db)
    .await?;

    // Months, days and time stay apart: a day is not 24 hours, a month is not 30 days.
    let mixed = PgInterval::new(14, 3, 4_000_000 * 3600 + 5_500_000);
    let a = Span::new()
        .set(Span::label, "mixed")
        .set(Span::len, mixed)
        .create()
        .on(&db)
        .await?;
    let b = Span::new()
        .set(Span::label, "neg")
        .set(Span::len, PgInterval::new(-1, -2, -3))
        .create()
        .on(&db)
        .await?;
    let c = Span::new()
        .set(Span::label, "none")
        .create()
        .on(&db)
        .await?;
    assert_eq!(Span::find(a.id).on(&db).await?.len, Some(mixed));
    assert_eq!(
        Span::find(b.id).on(&db).await?.len,
        Some(PgInterval::new(-1, -2, -3))
    );
    assert_eq!(Span::find(c.id).on(&db).await?.len, None);

    // The builders and the `chrono::Duration` conversion agree with what PostgreSQL stores.
    assert_eq!(PgInterval::years(1), PgInterval::months(12));
    assert_eq!(PgInterval::hours(1), PgInterval::minutes(60));
    assert_eq!(PgInterval::hours(1), PgInterval::seconds(3600));
    assert_eq!(
        PgInterval::from(chrono::Duration::seconds(90)),
        PgInterval::seconds(90)
    );
    assert_eq!(
        PgInterval::days(1).plus(PgInterval::months(1)),
        PgInterval::new(1, 1, 0)
    );

    // PostgreSQL orders by its own normalised length (a month is 30 days, a day 24 hours).
    let hours25 = Span::new()
        .set(Span::label, "h25")
        .set(Span::len, PgInterval::hours(25))
        .create()
        .on(&db)
        .await?;
    let found = Span::query()
        .filter(Span::len.gt(PgInterval::days(1)))
        .order(Span::label.asc())
        .all()
        .on(&db)
        .await?;
    let labels: Vec<_> = found.iter().map(|s| s.label.as_str()).collect();
    assert_eq!(labels, ["h25", "mixed"]);
    assert_eq!(
        Span::find(hours25.id).on(&db).await?.len,
        Some(PgInterval::hours(25))
    );
    Ok(())
}
