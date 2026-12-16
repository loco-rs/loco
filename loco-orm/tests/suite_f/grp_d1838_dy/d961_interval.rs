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
    .run(&db)
    .await?;
    let err = Span::new()
        .label("x")
        .len(PgInterval::days(1))
        .create(&db)
        .await
        .unwrap_err();
    assert!(matches!(err, Error::Unsupported { .. }), "{err:?}");
    Ok(())
}

#[tokio::test]
async fn interval_round_trip_and_order() -> Result<()> {
    let Ok(url) = std::env::var("ORM_PG_URL") else {
        eprintln!("d961_interval: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    raw::execute("DROP TABLE IF EXISTS d961_spans")
        .run(&db)
        .await?;
    raw::execute(
        "CREATE TABLE d961_spans (id bigserial PRIMARY KEY, label text NOT NULL, len interval)",
    )
    .run(&db)
    .await?;

    // Months, days and time stay apart: a day is not 24 hours, a month is not 30 days.
    let mixed = PgInterval::new(14, 3, 4_000_000 * 3600 + 5_500_000);
    let a = Span::new().label("mixed").len(mixed).create(&db).await?;
    let b = Span::new()
        .label("neg")
        .len(PgInterval::new(-1, -2, -3))
        .create(&db)
        .await?;
    let c = Span::new().label("none").create(&db).await?;
    assert_eq!(Span::find(a.id, &db).await?.len, Some(mixed));
    assert_eq!(
        Span::find(b.id, &db).await?.len,
        Some(PgInterval::new(-1, -2, -3))
    );
    assert_eq!(Span::find(c.id, &db).await?.len, None);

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
        .label("h25")
        .len(PgInterval::hours(25))
        .create(&db)
        .await?;
    let found = Span::query()
        .filter(Span::len.gt(PgInterval::days(1)))
        .order(Span::label.asc())
        .all(&db)
        .await?;
    let labels: Vec<_> = found.iter().map(|s| s.label.as_str()).collect();
    assert_eq!(labels, ["h25", "mixed"]);
    assert_eq!(
        Span::find(hours25.id, &db).await?.len,
        Some(PgInterval::hours(25))
    );
    Ok(())
}
