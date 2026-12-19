//! Interval arithmetic and functions (D1605): `+`, `-`, `*`, `/`, negation, `justify_*`,
//! epoch seconds, and `timestamp ± interval`. PostgreSQL only; SQLite reports `Unsupported`.

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::pg::{IntervalOps, PgInterval, TimestampShift};
use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::Dialect;

#[model(table_name = "d1605_spans")]
pub struct Span {
    pub id: Id<Span>,
    pub label: String,
    pub len: Option<PgInterval>,
    pub at: Option<Timestamp>,
}

const HOUR: i64 = 3_600_000_000;

#[test]
fn sql_snapshots() {
    let cases: [(&str, Query<Span>, &str); 4] = [
        (
            "plus",
            Span::query().filter(Span::len.plus(PgInterval::days(1)).gt(PgInterval::days(2))),
            r#""d1605_spans"."len" + "#,
        ),
        (
            "times",
            Span::query().filter(Span::len.times(2.0f64).gt(PgInterval::days(2))),
            r#""d1605_spans"."len" * "#,
        ),
        (
            "justify",
            Span::query().filter(Span::len.justify().gt(PgInterval::days(2))),
            r#"justify_interval("d1605_spans"."len")"#,
        ),
        (
            "shift",
            Span::query().filter(Span::at.shifted_by(PgInterval::days(1)).gt(Span::at)),
            r#""d1605_spans"."at" + "#,
        ),
    ];
    for (name, q, want) in cases {
        let pg = q
            .clone()
            .select(Span::id)
            .to_sql(Dialect::Postgres)
            .unwrap();
        assert!(pg.contains(want), "{name}: {pg}");
        assert!(
            q.select(Span::id).to_sql(Dialect::Sqlite).is_err(),
            "{name}: sqlite must refuse"
        );
    }
}

#[tokio::test]
async fn interval_ops() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("d1605_interval_ops: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    raw::execute("DROP TABLE IF EXISTS d1605_spans")
        .run()
        .on(&db)
        .await?;
    raw::execute(
        "CREATE TABLE d1605_spans (id bigserial PRIMARY KEY, label text NOT NULL, \
         len interval, at timestamptz)",
    )
    .run()
    .on(&db)
    .await?;
    let base: Timestamp = "2024-01-31T00:00:00Z".parse().unwrap();
    Span::new()
        .set(Span::label, "a")
        .set(Span::len, PgInterval::new(0, 1, 36 * HOUR))
        .set(Span::at, base)
        .create()
        .on(&db)
        .await?;
    Span::new()
        .set(Span::label, "none")
        .create()
        .on(&db)
        .await?;

    let one = |q: Query<Span>| q.filter(Span::label.eq("a"));
    let sum: (Option<PgInterval>,) = one(Span::query())
        .select((Span::len.plus(PgInterval::days(2)),))
        .one()
        .on(&db)
        .await?;
    assert_eq!(sum.0, Some(PgInterval::new(0, 3, 36 * HOUR)));
    let diff: (Option<PgInterval>,) = one(Span::query())
        .select((Span::len.minus(PgInterval::new(0, 0, 12 * HOUR)),))
        .one()
        .on(&db)
        .await?;
    assert_eq!(diff.0, Some(PgInterval::new(0, 1, 24 * HOUR)));
    let dbl: (Option<PgInterval>,) = one(Span::query())
        .select((Span::len.times(2.0f64),))
        .one()
        .on(&db)
        .await?;
    assert_eq!(dbl.0, Some(PgInterval::new(0, 2, 72 * HOUR)));
    let half: (Option<PgInterval>,) = one(Span::query())
        .select((Span::len.divided_by(2.0f64),))
        .one()
        .on(&db)
        .await?;
    assert_eq!(half.0, Some(PgInterval::new(0, 0, 30 * HOUR)));
    let neg: (Option<PgInterval>,) = one(Span::query())
        .select((Span::len.negate(),))
        .one()
        .on(&db)
        .await?;
    assert_eq!(neg.0, Some(PgInterval::new(0, -1, -36 * HOUR)));
    let jh: (Option<PgInterval>,) = one(Span::query())
        .select((Span::len.justify_hours(),))
        .one()
        .on(&db)
        .await?;
    assert_eq!(jh.0, Some(PgInterval::new(0, 2, 12 * HOUR)));
    let secs: (Option<f64>,) = one(Span::query())
        .select((Span::len.epoch_seconds(),))
        .one()
        .on(&db)
        .await?;
    assert_eq!(secs.0, Some((24.0 + 36.0) * 3600.0));
    let shifted: (Option<Timestamp>,) = one(Span::query())
        .select((Span::at.shifted_by(PgInterval::months(1)),))
        .one()
        .on(&db)
        .await?;
    assert_eq!(
        shifted.0,
        Some("2024-02-29T00:00:00Z".parse::<Timestamp>().unwrap())
    );
    let back: (Option<Timestamp>,) = one(Span::query())
        .select((Span::at.shifted_back_by(PgInterval::days(1)),))
        .one()
        .on(&db)
        .await?;
    assert_eq!(
        back.0,
        Some("2024-01-30T00:00:00Z".parse::<Timestamp>().unwrap())
    );
    // A predicate over arithmetic, and NULL stays NULL.
    let longer = Span::query()
        .filter(Span::len.times(2.0f64).gt(PgInterval::days(3)))
        .all()
        .on(&db)
        .await?;
    assert_eq!(longer.len(), 1);
    Ok(())
}
