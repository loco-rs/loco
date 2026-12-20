//! PostgreSQL range columns (unit EA, D709): Rails `adapters/postgresql/range_test.rb`.
//!
//! Native tests like `ea_pg_hstore`: no oracle trace is recorded for ranges. The columns are
//! typed `PgRange<T>`; PostgreSQL runs when `ORM_PG_URL` is set. Rails' empty range reads back as
//! `nil`; here it is `Some(PgRange::Empty)`, and `a...a` writes as that empty range.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use super::scratch;
use std::ops::Bound::{Excluded, Included, Unbounded};

use chrono::{NaiveDate, NaiveDateTime, TimeZone, Utc};
use loco_orm::migrate::reflect::PgKind;
use loco_orm::pg::PgRange;
use loco_orm::prelude::*;
use loco_orm::raw;
use rust_decimal::Decimal;

static LOCK: scratch::Serial = scratch::Serial::new("ea_pg_range_LOCK");

type Ts = chrono::DateTime<Utc>;

#[model(table_name = "ea_ranges")]
pub struct Rng {
    pub id: Id<Rng>,
    pub date_range: Option<PgRange<NaiveDate>>,
    pub num_range: Option<PgRange<Decimal>>,
    pub ts_range: Option<PgRange<NaiveDateTime>>,
    pub tstz_range: Option<PgRange<Ts>>,
    pub int4_range: Option<PgRange<i32>>,
    pub int8_range: Option<PgRange<i64>>,
}

const fn date(y: i32, m: u32, d: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(y, m, d).unwrap()
}

const fn naive(y: i32, mo: u32, d: u32, h: u32, mi: u32, s: u32, us: u32) -> NaiveDateTime {
    date(y, mo, d)
        .and_hms_micro_opt(h, mi, s, us)
        .expect("a valid time")
}

fn utc(y: i32, mo: u32, d: u32, h: u32, mi: u32, s: u32, us: u32) -> Ts {
    Utc.from_utc_datetime(&naive(y, mo, d, h, mi, s, us))
}

fn dec(s: &str) -> Decimal {
    s.parse().unwrap()
}

const fn incl<T>(a: T, b: T) -> PgRange<T> {
    PgRange::new(Included(a), Included(b))
}

const fn half<T>(a: T, b: T) -> PgRange<T> {
    PgRange::new(Included(a), Excluded(b))
}

const fn from<T>(a: T) -> PgRange<T> {
    PgRange::new(Included(a), Unbounded)
}

const fn to<T>(b: T) -> PgRange<T> {
    PgRange::new(Unbounded, Excluded(b))
}

#[allow(
    clippy::unnecessary_wraps,
    reason = "the return type matches the signature its caller expects"
)]
const fn none<T>() -> Option<PgRange<T>> {
    Some(PgRange::empty())
}

const fn all<T>() -> PgRange<T> {
    PgRange::new(Unbounded, Unbounded)
}

/// Creates the table and Rails' five rows (ids 101-105), as `setup` does.
async fn setup() -> Option<(Db, scratch::SerialGuard)> {
    let guard = LOCK.lock().await;
    let Ok(url) = crate::common::pg_test_url() else {
        eprintln!("ea_pg_range: ORM_PG_URL is not set; the Postgres run is skipped");
        return None;
    };
    let db = Db::connect(&url).await.unwrap();
    for sql in [
        "DROP TABLE IF EXISTS ea_ranges",
        "CREATE TABLE ea_ranges (id bigserial PRIMARY KEY, date_range daterange, num_range numrange, \
         ts_range tsrange, tstz_range tstzrange, int4_range int4range, int8_range int8range)",
    ] {
        raw::execute(sql).run().on(&db).await.unwrap();
    }
    let rows = [
        (
            101,
            "[''2012-01-02'', ''2012-01-04'']",
            "[0.1, 0.2]",
            "[''2010-01-01 14:30'', ''2011-01-01 14:30'']",
            "[''2010-01-01 14:30:00+05'', ''2011-01-01 14:30:00-03'']",
            "[1, 10]",
            "[10, 100]",
        ),
        (
            102,
            "[''2012-01-02'', ''2012-01-04'')",
            "[0.1, 0.2)",
            "[''2010-01-01 14:30'', ''2011-01-01 14:30'')",
            "[''2010-01-01 14:30:00+05'', ''2011-01-01 14:30:00-03'')",
            "[1, 10)",
            "[10, 100)",
        ),
        (
            103,
            "[''2012-01-02'',]",
            "[0.1,]",
            "[''2010-01-01 14:30'',]",
            "[''2010-01-01 14:30:00+05'',]",
            "[1,]",
            "[10,]",
        ),
        (104, "[,]", "[,]", "[,]", "[,]", "[,]", "[,]"),
        (
            105,
            "[''2012-01-02'', ''2012-01-02'')",
            "[0.1, 0.1)",
            "[''2010-01-01 14:30'', ''2010-01-01 14:30'')",
            "[''2010-01-01 14:30:00+05'', ''2010-01-01 06:30:00-03'')",
            "[1, 1)",
            "[10, 10)",
        ),
    ];
    for (id, d, n, ts, tz, i4, i8) in rows {
        // Rails writes these through a quoted heredoc, so the doubled quotes are SQL text.
        let unq = |s: &str| s.replace("''", "'");
        raw::execute(&format!(
            "INSERT INTO ea_ranges (id, date_range, num_range, ts_range, tstz_range, int4_range, \
             int8_range) VALUES ({id}, '{}', '{}', '{}', '{}', '{}', '{}')",
            unq(d).replace('\'', "''"),
            n,
            unq(ts).replace('\'', "''"),
            unq(tz).replace('\'', "''"),
            i4,
            i8
        ))
        .run()
        .on(&db)
        .await
        .unwrap();
    }
    Some((db, guard))
}

async fn drop_table(db: &Db) {
    raw::execute("DROP TABLE IF EXISTS ea_ranges")
        .run()
        .on(db)
        .await
        .unwrap();
}

async fn row(db: &Db, id: i64) -> Rng {
    Rng::find(id).on(db).await.unwrap()
}

#[tokio::test]
async fn data_type_of_range_types() {
    let Some((db, _g)) = setup().await else {
        return;
    };
    for (name, kind) in [
        ("date_range", PgKind::DateRange),
        ("num_range", PgKind::NumRange),
        ("ts_range", PgKind::TsRange),
        ("tstz_range", PgKind::TsTzRange),
        ("int4_range", PgKind::Int4Range),
        ("int8_range", PgKind::Int8Range),
    ] {
        let col = db
            .schema()
            .column("ea_ranges", name)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(col.pg_kind(), Some(kind), "{name}");
    }
    drop_table(&db).await;
}

#[tokio::test]
async fn range_values_of_every_subtype() {
    let Some((db, _g)) = setup().await else {
        return;
    };
    let (r1, r2, r3, r4, r5) = (
        row(&db, 101).await,
        row(&db, 102).await,
        row(&db, 103).await,
        row(&db, 104).await,
        row(&db, 105).await,
    );
    // test_int4range_values: PostgreSQL canonicalises `[1,10]` to `[1,11)`.
    assert_eq!(r1.int4_range, Some(half(1, 11)));
    assert_eq!(r2.int4_range, Some(half(1, 10)));
    assert_eq!(r3.int4_range, Some(from(1)));
    assert_eq!(r4.int4_range, Some(all()));
    assert_eq!(r5.int4_range, none());
    // test_int8range_values.
    assert_eq!(r1.int8_range, Some(half(10, 101)));
    assert_eq!(r2.int8_range, Some(half(10, 100)));
    assert_eq!(r3.int8_range, Some(from(10)));
    assert_eq!(r4.int8_range, Some(all()));
    assert_eq!(r5.int8_range, none());
    // test_daterange_values.
    assert_eq!(
        r1.date_range,
        Some(half(date(2012, 1, 2), date(2012, 1, 5)))
    );
    assert_eq!(
        r2.date_range,
        Some(half(date(2012, 1, 2), date(2012, 1, 4)))
    );
    assert_eq!(r3.date_range, Some(from(date(2012, 1, 2))));
    assert_eq!(r4.date_range, Some(all()));
    assert_eq!(r5.date_range, none());
    // test_numrange_values: a continuous range keeps its bounds as written.
    assert_eq!(r1.num_range, Some(incl(dec("0.1"), dec("0.2"))));
    assert_eq!(r2.num_range, Some(half(dec("0.1"), dec("0.2"))));
    assert_eq!(r3.num_range, Some(from(dec("0.1"))));
    assert_eq!(r4.num_range, Some(all()));
    assert_eq!(r5.num_range, none());
    // test_tsrange_values.
    let t = naive(2010, 1, 1, 14, 30, 0, 0);
    let t2 = naive(2011, 1, 1, 14, 30, 0, 0);
    assert_eq!(r1.ts_range, Some(incl(t, t2)));
    assert_eq!(r2.ts_range, Some(half(t, t2)));
    assert_eq!(r3.ts_range, Some(from(t)));
    assert_eq!(r4.ts_range, Some(all()));
    assert_eq!(r5.ts_range, none());
    // test_tstzrange_values: `14:30+05` is 09:30 UTC and `14:30-03` is 17:30 UTC.
    let z = utc(2010, 1, 1, 9, 30, 0, 0);
    let z2 = utc(2011, 1, 1, 17, 30, 0, 0);
    assert_eq!(r1.tstz_range, Some(incl(z, z2)));
    assert_eq!(r2.tstz_range, Some(half(z, z2)));
    assert_eq!(r3.tstz_range, Some(from(z)));
    assert_eq!(r4.tstz_range, Some(all()));
    assert_eq!(r5.tstz_range, none());
    drop_table(&db).await;
}

/// Writes `value` through a new row (`create_*`) and again through an update of row 101
/// (`update_*`), and reads each back from the table.
macro_rules! round_trips {
    ($db:expr, $col:ident, $value:expr) => {{
        let value = $value;
        let made = Rng::new()
            .set(Rng::$col, value.clone())
            .create()
            .on($db)
            .await
            .unwrap();
        assert_eq!(made.$col, Some(value.clone()));
        assert_eq!(
            Rng::find(made.id).on($db).await.unwrap().$col,
            Some(value.clone())
        );
        let first = row($db, 101).await;
        let first = first
            .change()
            .set(Rng::$col, value.clone())
            .update()
            .on($db)
            .await
            .unwrap();
        assert_eq!(row($db, 101).await.$col, Some(value));
        first
    }};
}

#[tokio::test]
async fn create_and_update_discrete_ranges() {
    let Some((db, _g)) = setup().await else {
        return;
    };
    // test_create_int4range / test_update_int4range: `3...50` and `6...10` read back as written;
    // `3...3` is the empty range.
    round_trips!(&db, int4_range, half(3, 50));
    round_trips!(&db, int4_range, half(6, 10));
    let first = row(&db, 101)
        .await
        .change()
        .set(Rng::int4_range, half(3, 3))
        .update()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(first.int4_range, Some(PgRange::empty()));
    assert_eq!(row(&db, 101).await.int4_range, Some(PgRange::empty()));
    // test_create_int8range / test_update_int8range.
    round_trips!(&db, int8_range, half(30, 50));
    round_trips!(&db, int8_range, half(60_000, 10_000_000));
    let first = row(&db, 101)
        .await
        .change()
        .set(Rng::int8_range, half(39_999, 39_999))
        .update()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(first.int8_range, Some(PgRange::empty()));
    // test_create_daterange / test_update_daterange.
    round_trips!(&db, date_range, half(date(2012, 1, 1), date(2013, 1, 1)));
    round_trips!(&db, date_range, half(date(2012, 2, 3), date(2012, 2, 10)));
    let first = row(&db, 101)
        .await
        .change()
        .set(Rng::date_range, half(date(2012, 2, 3), date(2012, 2, 3)))
        .update()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(first.date_range, Some(PgRange::empty()));
    // test_create_numrange / test_update_numrange.
    round_trips!(&db, num_range, half(dec("0.5"), dec("1")));
    let first = row(&db, 101)
        .await
        .change()
        .set(Rng::num_range, half(dec("0.5"), dec("0.5")))
        .update()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(first.num_range, Some(PgRange::empty()));
    assert_eq!(row(&db, 101).await.num_range, Some(PgRange::empty()));
    drop_table(&db).await;
}

#[tokio::test]
async fn create_and_update_timestamp_ranges() {
    let Some((db, _g)) = setup().await else {
        return;
    };
    // test_create_tsrange / test_update_tsrange / test_escaped_tsrange.
    round_trips!(
        &db,
        ts_range,
        half(
            naive(2010, 1, 1, 14, 30, 0, 0),
            naive(2011, 2, 2, 14, 30, 0, 0)
        )
    );
    let same = naive(2010, 1, 1, 14, 30, 0, 0);
    let first = row(&db, 101)
        .await
        .change()
        .set(Rng::ts_range, half(same, same))
        .update()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(first.ts_range, Some(PgRange::empty()));
    // The year -1000 is 1001 BC, which PostgreSQL prints with an era suffix.
    round_trips!(
        &db,
        ts_range,
        half(
            naive(-1000, 1, 1, 14, 30, 0, 0),
            naive(2020, 2, 2, 14, 30, 0, 0)
        )
    );
    // test_unbounded_tsrange: `time..nil` and `nil..time`, closed and half-open.
    let time = naive(2010, 1, 1, 14, 30, 0, 0);
    round_trips!(&db, ts_range, from(time));
    round_trips!(&db, ts_range, to(time));
    // test_create_tsrange_preserve_usec / test_update_tsrange_preserve_usec.
    round_trips!(
        &db,
        ts_range,
        half(
            naive(2010, 1, 1, 14, 30, 0, 125_435),
            naive(2011, 2, 2, 14, 30, 0, 225_435)
        )
    );
    let usec = naive(2010, 1, 1, 14, 30, 0, 142_432);
    let first = row(&db, 101)
        .await
        .change()
        .set(Rng::ts_range, half(usec, usec))
        .update()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(first.ts_range, Some(PgRange::empty()));
    drop_table(&db).await;
}

#[tokio::test]
async fn create_and_update_timestamptz_ranges() {
    let Some((db, _g)) = setup().await else {
        return;
    };
    // test_create_tstzrange: `14:30 +0100` and `14:30 CDT` are the same instants as the UTC ones.
    let range = half(utc(2010, 1, 1, 13, 30, 0, 0), utc(2011, 2, 2, 19, 30, 0, 0));
    round_trips!(&db, tstz_range, range);
    // test_update_tstzrange: `14:30 +0100` to `13:30 +0000` is one instant, so empty.
    let same = utc(2010, 1, 1, 13, 30, 0, 0);
    let first = row(&db, 101)
        .await
        .change()
        .set(Rng::tstz_range, half(same, same))
        .update()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(first.tstz_range, Some(PgRange::empty()));
    // test_escaped_tstzrange.
    round_trips!(
        &db,
        tstz_range,
        half(
            utc(-1000, 1, 1, 19, 30, 0, 0),
            utc(2020, 2, 2, 13, 30, 0, 0)
        )
    );
    // test_unbounded_tstzrange.
    let time = utc(2010, 1, 1, 19, 30, 0, 0);
    round_trips!(&db, tstz_range, from(time));
    round_trips!(&db, tstz_range, to(time));
    // test_create_tstzrange_preserve_usec / test_update_tstzrange_preserve_usec.
    round_trips!(
        &db,
        tstz_range,
        half(
            utc(2010, 1, 1, 13, 30, 0, 670_277),
            utc(2011, 2, 2, 19, 30, 0, 745_125)
        )
    );
    let usec = utc(2010, 1, 1, 13, 30, 0, 245_124);
    let first = row(&db, 101)
        .await
        .change()
        .set(Rng::tstz_range, half(usec, usec))
        .update()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(first.tstz_range, Some(PgRange::empty()));
    drop_table(&db).await;
}

#[tokio::test]
async fn where_and_update_all_with_ranges() {
    let Some((db, _g)) = setup().await else {
        return;
    };
    // test_where_by_attribute_with_range: `1..100` is `[1,101)` once stored.
    let made = Rng::new()
        .set(Rng::int4_range, incl(1, 100))
        .create()
        .on(&db)
        .await
        .unwrap();
    let found = Rng::query()
        .filter(Rng::int4_range.eq(incl(1, 100)))
        .first()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(found.map(|r| r.id), Some(made.id));
    // test_where_by_attribute_with_range_in_array.
    let found = Rng::query()
        .filter(Rng::int4_range.in_list([incl(1, 100)]))
        .first()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(found.map(|r| r.id), Some(made.id));
    // test_update_all_with_ranges.
    raw::execute("DELETE FROM ea_ranges")
        .run()
        .on(&db)
        .await
        .unwrap();
    Rng::new().create().on(&db).await.unwrap();
    Rng::query()
        .all_rows()
        .change()
        .set(Rng::int8_range, incl(1_i64, 100))
        .update_all()
        .on(&db)
        .await
        .unwrap();
    let first = Rng::query().first().on(&db).await.unwrap().unwrap();
    assert_eq!(first.int8_range, Some(half(1, 101)));
    drop_table(&db).await;
}
