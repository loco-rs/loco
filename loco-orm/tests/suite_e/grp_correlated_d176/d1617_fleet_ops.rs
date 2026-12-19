//! Two operators the `fleet` corpus app needed (D1617): array `contains`/`overlaps` on a `varchar[]`
//! column (PostgreSQL has no `varchar[] @> text[]`, so the column is cast to `text[]`), and
//! `RangeOps` on a column of a user-defined range type (`contains_value`, `lower_bound`). The SQL is
//! checked on both dialects (SQLite is `Unsupported`); the live run needs `ORM_PG_URL`.

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use std::ops::Bound;

use loco_orm::pg::{CustomRange, CustomRangeType, PgRange};
use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::Dialect;

pub struct Km;
impl CustomRangeType for Km {
    const NAME: &'static str = "d1617_floatrange";
    const MULTI_NAME: &'static str = "d1617_floatmultirange";
    type Subtype = f64;
}

#[model(table_name = "d1617_cars")]
pub struct Car {
    pub id: Id<Car>,
    pub tags: Vec<String>,
    pub band: PgRange<CustomRange<Km>>,
}

const fn band(lo: f64, hi: f64) -> PgRange<CustomRange<Km>> {
    PgRange::new(
        Bound::Included(CustomRange(lo)),
        Bound::Excluded(CustomRange(hi)),
    )
}

fn tags(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| (*s).to_owned()).collect()
}

#[test]
fn sql_on_both_dialects() -> Result<()> {
    let q = Car::filter(
        Car::tags.contains(tags(&["a"])) & Car::band.contains_value(CustomRange::<Km>(1.0)),
    );
    let pg = q.to_sql(Dialect::Postgres)?;
    assert!(
        pg.contains("CAST(\"d1617_cars\".\"tags\" AS text[]) @>"),
        "{pg}"
    );
    assert!(pg.contains("\"band\" @>"), "{pg}");
    {
        let dialect = Dialect::Sqlite;
        assert!(
            matches!(q.to_sql(dialect), Err(loco_orm::Error::Unsupported { .. })),
            "{dialect:?}"
        );
    }
    Ok(())
}

#[tokio::test]
async fn varchar_array_and_custom_range_operators() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("d1617_fleet_ops: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    raw::execute("DROP TABLE IF EXISTS d1617_cars")
        .run()
        .on(&db)
        .await?;
    raw::execute("DROP TYPE IF EXISTS d1617_floatrange CASCADE")
        .run()
        .on(&db)
        .await?;
    raw::execute(
        "CREATE TYPE d1617_floatrange AS RANGE (subtype = float8, subtype_diff = float8mi)",
    )
    .run()
    .on(&db)
    .await?;
    raw::execute(
        "CREATE TABLE d1617_cars (id bigserial PRIMARY KEY, tags varchar[] NOT NULL, band d1617_floatrange NOT NULL)",
    )
    .run().on(&db)
    .await?;
    let a = Car::new()
        .set(Car::tags, tags(&["city", "ev"]))
        .set(Car::band, band(0.0, 50.0))
        .create()
        .on(&db)
        .await?;
    let b = Car::new()
        .set(Car::tags, tags(&["tow"]))
        .set(Car::band, band(40.0, 90.0))
        .create()
        .on(&db)
        .await?;

    let ids = |v: Vec<Car>| v.into_iter().map(|c| c.id).collect::<Vec<_>>();
    assert_eq!(
        ids(Car::filter(Car::tags.contains(tags(&["ev", "city"])))
            .order(Car::id)
            .all()
            .on(&db)
            .await?),
        vec![a.id]
    );
    assert_eq!(
        ids(Car::filter(Car::tags.overlaps(tags(&["tow", "x"])))
            .order(Car::id)
            .all()
            .on(&db)
            .await?),
        vec![b.id]
    );
    assert_eq!(
        ids(
            Car::filter(Car::band.contains_value(CustomRange::<Km>(45.0)))
                .order(Car::id)
                .all()
                .on(&db)
                .await?
        ),
        vec![a.id, b.id]
    );
    assert_eq!(
        ids(
            Car::filter(Car::band.contains_value(CustomRange::<Km>(50.0)))
                .order(Car::id)
                .all()
                .on(&db)
                .await?
        ),
        vec![b.id]
    );
    let lowers: Vec<Option<CustomRange<Km>>> = Car::query()
        .select(Car::band.lower_bound())
        .order(Car::id)
        .all()
        .on(&db)
        .await?;
    assert_eq!(
        lowers
            .iter()
            .map(|l| l.as_ref().map(|c| c.0))
            .collect::<Vec<_>>(),
        vec![Some(0.0), Some(40.0)]
    );
    raw::execute("DROP TABLE d1617_cars").run().on(&db).await?;
    raw::execute("DROP TYPE d1617_floatrange")
        .run()
        .on(&db)
        .await?;
    Ok(())
}
