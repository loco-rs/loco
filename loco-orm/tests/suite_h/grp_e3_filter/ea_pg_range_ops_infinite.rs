//! Operators over a range whose bounds may be infinite (unit EA, D719). A `PgRange<Infinitable<_>>`
//! column has every `RangeOps` operator; `contains_value`, `lower_bound` and `upper_bound`
//! (`RangePointOps`) stay with ranges whose bound type is itself a column type. PostgreSQL only; the
//! live run needs `ORM_PG_URL`.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use std::ops::Bound::{Excluded, Included};

use loco_orm::pg::{Infinitable, PgRange};
use loco_orm::prelude::*;
use loco_orm::raw;
use rust_decimal::Decimal;

#[model(table_name = "ea19_bands")]
pub struct Band {
    pub id: Id<Band>,
    pub name: String,
    pub reading: PgRange<Infinitable<Decimal>>,
    pub plain: PgRange<i32>,
}

fn d(n: i64) -> Infinitable<Decimal> {
    Infinitable::Finite(Decimal::new(n, 0))
}

#[tokio::test]
async fn infinite_range_operators() {
    let Ok(url) = crate::common::pg_test_url() else {
        eprintln!("ea_pg_range_ops_infinite: ORM_PG_URL is not set; the Postgres run is skipped");
        return;
    };
    let db = Db::connect(&url).await.unwrap();
    raw::execute("DROP TABLE IF EXISTS ea19_bands")
        .run()
        .on(&db)
        .await
        .unwrap();
    raw::execute(
        "CREATE TABLE ea19_bands (id bigserial PRIMARY KEY, name text NOT NULL, \
         reading numrange NOT NULL, plain int4range NOT NULL)",
    )
    .run()
    .on(&db)
    .await
    .unwrap();
    for (name, reading, plain) in [
        (
            "low",
            PgRange::new(Included(d(0)), Excluded(d(12))),
            PgRange::new(Included(0), Excluded(12)),
        ),
        (
            "high",
            PgRange::new(Included(d(35)), Excluded(Infinitable::Infinity)),
            PgRange::new(Included(35), Excluded(99)),
        ),
        ("none", PgRange::Empty, PgRange::Empty),
    ] {
        Band::new()
            .set(Band::name, name)
            .set(Band::reading, reading)
            .set(Band::plain, plain)
            .create()
            .on(&db)
            .await
            .unwrap();
    }
    let names = |rows: Vec<Band>| rows.into_iter().map(|b| b.name).collect::<Vec<_>>();
    let point = |n: i64| PgRange::new(Included(d(n)), Included(d(n)));

    // A point asked as the closed range [n,n]; the unbounded top holds any size.
    let has = |n| Band::filter(Band::reading.contains(point(n))).order(Band::id);
    assert_eq!(names(has(5).all().on(&db).await.unwrap()), ["low"]);
    assert_eq!(
        names(has(12).all().on(&db).await.unwrap()),
        Vec::<String>::new()
    );
    assert_eq!(
        names(has(1_000_000_000).all().on(&db).await.unwrap()),
        ["high"]
    );

    let top = PgRange::new(Included(d(100)), Excluded(Infinitable::Infinity));
    assert_eq!(
        names(
            Band::filter(Band::reading.overlaps(top.clone()))
                .all()
                .on(&db)
                .await
                .unwrap()
        ),
        ["high"]
    );
    assert_eq!(
        names(
            Band::filter(Band::reading.is_empty())
                .all()
                .on(&db)
                .await
                .unwrap()
        ),
        ["none"]
    );
    // The plain range keeps its element operators.
    assert_eq!(
        names(
            Band::filter(Band::plain.contains_value(40))
                .all()
                .on(&db)
                .await
                .unwrap()
        ),
        ["high"]
    );
    let lows: Vec<(String, Option<i32>)> = Band::query()
        .select((Band::name, Band::plain.lower_bound()))
        .order(Band::id)
        .all()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(
        lows,
        [
            ("low".into(), Some(0)),
            ("high".into(), Some(35)),
            ("none".into(), None)
        ]
    );
    // The infinite bound reads back.
    let high = Band::filter(Band::name.eq("high"))
        .first()
        .on(&db)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        high.reading,
        PgRange::new(Included(d(35)), Excluded(Infinitable::Infinity))
    );
    raw::execute("DROP TABLE ea19_bands")
        .run()
        .on(&db)
        .await
        .unwrap();
}
