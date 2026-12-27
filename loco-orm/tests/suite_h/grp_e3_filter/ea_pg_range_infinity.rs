//! Rails `range_test` infinity and endless rows: `test_infinity_values`,
//! `test_endless_range_values`, and the string parse of custom-subtype ranges. Rails spells an
//! endless range with `Float::INFINITY`; here it is an `Unbounded` bound, and an infinite bound of a float
//! subtype is written as none. PostgreSQL only; the live run needs `ORM_PG_URL`.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use std::ops::Bound::{Excluded, Included, Unbounded};

use loco_orm::migrate::{Change, ColType, Direction, Migrations, Migrator, Schema};
use loco_orm::pg::{parse_blank_as_none, CustomRange, CustomRangeType, PgRange};
use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::Dialect;

pub struct FloatRange;
impl CustomRangeType for FloatRange {
    const NAME: &'static str = "ea17_floatrange";
    const MULTI_NAME: &'static str = "ea17_floatmultirange";
    type Subtype = f64;
}
type Floats = PgRange<CustomRange<FloatRange>>;

const fn f(v: f64) -> CustomRange<FloatRange> {
    CustomRange(v)
}

#[model(table_name = "ea17_ranges")]
pub struct Rng {
    pub id: Id<Rng>,
    pub int4_range: Option<PgRange<i32>>,
    pub int8_range: Option<PgRange<i64>>,
    pub float_range: Option<Floats>,
}

struct Create;
impl Change for Create {
    fn change(&self, s: &mut Schema) {
        s.create_range_type("ea17_floatrange", ColType::Double, Some("float8mi"), None);
        s.create_table("ea17_ranges", |t| {
            t.id();
            t.int4range("int4_range").null();
            t.int8range("int8_range").null();
            t.composite("float_range", "ea17_floatrange").null();
        });
    }
}

#[test]
fn custom_range_text_parses_like_postgres() {
    // FromStr over a user-defined subtype.
    let r: Floats = "[0.5,0.7)".parse().unwrap();
    assert_eq!(r, PgRange::new(Included(f(0.5)), Excluded(f(0.7))));
    assert!("".parse::<Floats>().is_err());
    assert_eq!(parse_blank_as_none::<Floats>(""), Ok(None));
    assert!("[x,1)".parse::<Floats>().is_err());
    assert!("(0.5,1)".parse::<Floats>().is_err());
    let open: Floats = "[0.5,)".parse().unwrap();
    assert_eq!(open, PgRange::new(Included(f(0.5)), Unbounded));
}

#[tokio::test]
async fn infinity_and_endless_values() {
    let Ok(url) = crate::common::pg_test_url() else {
        eprintln!("ea_pg_range_infinity: ORM_PG_URL is not set; the Postgres run is skipped");
        return;
    };
    let db = Db::connect(&url).await.unwrap();
    raw::execute("DROP TABLE IF EXISTS ea17_ranges")
        .run()
        .on(&db)
        .await
        .unwrap();
    raw::execute("DROP TYPE IF EXISTS ea17_floatrange")
        .run()
        .on(&db)
        .await
        .unwrap();
    let plan = Migrator::new(&db, Migrations::new().add(1, "ea17", Create))
        .plan(Direction::Up, Dialect::Postgres)
        .unwrap()
        .join(";");
    for stmt in plan.split(';').filter(|q| !q.trim().is_empty()) {
        raw::execute(stmt).run().on(&db).await.unwrap();
    }

    // test_infinity_values: infinite bounds. An int range's infinite bound is no bound at all
    // (an endless range), and that of a float range is written as none.
    let both = PgRange::new(Included(f(f64::NEG_INFINITY)), Excluded(f(f64::INFINITY)));
    let row = Rng::new()
        .set(Rng::int4_range, PgRange::new(Included(1), Unbounded))
        .set(Rng::int8_range, PgRange::new(Unbounded, Excluded(1)))
        .set(Rng::float_range, both)
        .create()
        .on(&db)
        .await
        .unwrap();
    let got = Rng::find(row.id).on(&db).await.unwrap();
    assert_eq!(got.int4_range, Some(PgRange::new(Included(1), Unbounded)));
    assert_eq!(got.int8_range, Some(PgRange::new(Unbounded, Excluded(1))));
    assert_eq!(got.float_range, Some(PgRange::new(Unbounded, Unbounded)));

    // test_endless_range_values: 1.., 10.., 0.5..
    let row = Rng::new()
        .set(Rng::int4_range, PgRange::new(Included(1), Unbounded))
        .set(Rng::int8_range, PgRange::new(Included(10), Unbounded))
        .set(Rng::float_range, PgRange::new(Included(f(0.5)), Unbounded))
        .create()
        .on(&db)
        .await
        .unwrap();
    let got = Rng::find(row.id).on(&db).await.unwrap();
    assert_eq!(got.int4_range, Some(PgRange::new(Included(1), Unbounded)));
    assert_eq!(got.int8_range, Some(PgRange::new(Included(10), Unbounded)));
    assert_eq!(
        got.float_range,
        Some(PgRange::new(Included(f(0.5)), Unbounded))
    );

    // A literal the server parses (Rails' `1..Float::INFINITY` reaches PostgreSQL as `[1,)`).
    raw::execute(
        "INSERT INTO ea17_ranges (int4_range, float_range) VALUES ('[1,)', '[-infinity,infinity)')",
    )
    .run()
    .on(&db)
    .await
    .unwrap();
    let last = Rng::query()
        .order(Rng::id.desc())
        .first()
        .on(&db)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(last.int4_range, Some(PgRange::new(Included(1), Unbounded)));
    assert_eq!(
        last.float_range,
        Some(PgRange::new(
            Included(f(f64::NEG_INFINITY)),
            Excluded(f(f64::INFINITY))
        ))
    );
    raw::execute("DROP TABLE ea17_ranges")
        .run()
        .on(&db)
        .await
        .unwrap();
    raw::execute("DROP TYPE ea17_floatrange")
        .run()
        .on(&db)
        .await
        .unwrap();
}
