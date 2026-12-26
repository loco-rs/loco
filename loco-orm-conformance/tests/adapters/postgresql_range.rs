//! `adapters/postgresql/range_test.rb` (D2912): `daterange`, `numrange`, `tsrange`, `tstzrange`, `int4range`,
//! `int8range` and the user-defined `floatrange` / `stringrange`.
//!
//! A range reads as Ruby shows it: `{"__range": [begin, end, exclude_end]}`. PostgreSQL canonicalises a
//! discrete range to `[lower, upper)`; an unbounded end is `Float::INFINITY` for numbers and dates and `nil` for
//! a timestamp (`-Infinity...Infinity` when both ends are open); the empty range is `nil`.
use std::ops::Bound::{Excluded, Included, Unbounded};

use chrono::{NaiveDate, NaiveDateTime, TimeZone, Utc};
use loco_orm::migrate::prelude::*;
use loco_orm::migrate::ColType;
use loco_orm::pg::{CustomRange, CustomRangeType, PgRange, RangeBound};
use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm_conformance::mig::Mig;
use loco_orm_conformance::oracle::{
    check_held, check_holds, known_gap, rails_skipped, Dialect as OracleDialect,
};
use loco_orm_conformance::prelude::*;
use loco_orm_conformance::ser::Ser;
use rust_decimal::Decimal;
use serde_json::{json, Value};

type Ts = chrono::DateTime<Utc>;

pub struct FloatRange;
impl CustomRangeType for FloatRange {
    const NAME: &'static str = "floatrange";
    const MULTI_NAME: &'static str = "floatmultirange";
    type Subtype = f64;
}
pub struct StringRange;
impl CustomRangeType for StringRange {
    const NAME: &'static str = "stringrange";
    const MULTI_NAME: &'static str = "stringmultirange";
    type Subtype = String;
}

#[model(table_name = "postgresql_ranges")]
pub struct PostgresqlRange {
    pub id: Id<PostgresqlRange>,
    pub date_range: Option<PgRange<NaiveDate>>,
    pub num_range: Option<PgRange<Decimal>>,
    pub ts_range: Option<PgRange<NaiveDateTime>>,
    pub tstz_range: Option<PgRange<Ts>>,
    pub int4_range: Option<PgRange<i32>>,
    pub int8_range: Option<PgRange<i64>>,
    pub float_range: Option<PgRange<CustomRange<FloatRange>>>,
    pub string_range: Option<PgRange<CustomRange<StringRange>>>,
}

/// What an open end is in Ruby: `Float::INFINITY`, `BigDecimal("Infinity")` or `nil`.
#[derive(Clone, Copy)]
enum Open {
    Float,
    Decimal,
    Nil,
}

fn inf(open: Open, negative: bool) -> Value {
    let word = if negative { "-Infinity" } else { "Infinity" };
    match open {
        Open::Float => json!({"__float": word}),
        Open::Decimal => json!({"__decimal": word}),
        Open::Nil => Value::Null,
    }
}

/// The Ruby `Range` of a column value (`nil` for none and for the empty range).
#[allow(
    clippy::ref_option,
    reason = "the helper is called with `&row.column` at every call site; `Option<&T>` would need `.as_ref()` at each"
)]
fn rj<T: Ser>(r: &Option<PgRange<T>>, open: Open) -> Value {
    let Some(PgRange::Bounded { lower, upper }) = r else {
        return Value::Null;
    };
    let both = matches!((lower, upper), (Unbounded, Unbounded));
    let begin = match lower {
        Included(v) => v.ser(),
        Unbounded if both => inf(Open::Float, true).clone_as(open),
        Unbounded => inf(open, true),
        Excluded(_) => {
            panic!("The Ruby Range object does not support excluding the beginning of a Range")
        }
    };
    let (end, exclude_end) = match upper {
        Included(v) => (v.ser(), false),
        Excluded(v) => (v.ser(), true),
        Unbounded if both => (inf(Open::Float, false).clone_as(open), true),
        Unbounded => (inf(open, false), true),
    };
    json!({"__range": [begin, end, exclude_end]})
}

trait CloneAs {
    fn clone_as(self, open: Open) -> Value;
}
impl CloneAs for Value {
    /// Both ends open: Ruby shows `-Infinity...Infinity` in the type's own number (a timestamp's is a float).
    fn clone_as(self, open: Open) -> Value {
        match open {
            Open::Decimal => json!({"__decimal": self["__float"]}),
            _ => self,
        }
    }
}

/// `assert_equal value, range.attribute` after the round trip: Ruby compares the range it assigned with the one it read, so
/// the value is the assigned range when the read-back is the same range, and the read-back otherwise.
#[allow(
    clippy::ref_option,
    reason = "the helper is called with `&row.column` at every call site; `Option<&T>` would need `.as_ref()` at each"
)]
fn rt<T: Ser + PartialEq>(
    assigned: &PgRange<T>,
    ruby: Value,
    back: &Option<PgRange<T>>,
    open: Open,
) -> Value {
    if back.as_ref() == Some(assigned) {
        ruby
    } else {
        rj(back, open)
    }
}

const fn date(y: i32, m: u32, d: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(y, m, d).unwrap()
}
const fn naive(y: i32, mo: u32, d: u32, h: u32, mi: u32, s: u32, us: u32) -> NaiveDateTime {
    date(y, mo, d).and_hms_micro_opt(h, mi, s, us).unwrap()
}
fn utc(y: i32, mo: u32, d: u32, h: u32, mi: u32, s: u32, us: u32) -> Ts {
    Utc.from_utc_datetime(&naive(y, mo, d, h, mi, s, us))
}
fn dec(s: &str) -> Decimal {
    s.parse().unwrap()
}
const fn half<T>(a: T, b: T) -> PgRange<T> {
    PgRange::new(Included(a), Excluded(b))
}

/// `setup`: the two types, the table, and Rails' five rows (101-105).
async fn setup() -> Mig {
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_range_type("floatrange", ColType::Double, Some("float8mi"), None);
        s.create_range_type("stringrange", ColType::String(None), None, None);
        s.create_table("postgresql_ranges", |t| {
            t.id();
            t.daterange("date_range").null();
            t.numrange("num_range").null();
            t.tsrange("ts_range").null();
            t.tstzrange("tstz_range").null();
            t.int4range("int4_range").null();
            t.int8range("int8_range").null();
            t.composite("float_range", "floatrange").null();
            t.composite("string_range", "stringrange").null();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("setup: {e}"));
    let rows = [
        (
            101,
            "[''2012-01-02'', ''2012-01-04'']",
            "[0.1, 0.2]",
            "[''2010-01-01 14:30'', ''2011-01-01 14:30'']",
            "[''2010-01-01 14:30:00+05'', ''2011-01-01 14:30:00-03'']",
            "[1, 10]",
            "[10, 100]",
            "[0.5, 0.7]",
        ),
        (
            102,
            "[''2012-01-02'', ''2012-01-04'')",
            "[0.1, 0.2)",
            "[''2010-01-01 14:30'', ''2011-01-01 14:30'')",
            "[''2010-01-01 14:30:00+05'', ''2011-01-01 14:30:00-03'')",
            "[1, 10)",
            "[10, 100)",
            "[0.5, 0.7)",
        ),
        (
            103,
            "[''2012-01-02'',]",
            "[0.1,]",
            "[''2010-01-01 14:30'',]",
            "[''2010-01-01 14:30:00+05'',]",
            "[1,]",
            "[10,]",
            "[0.5,]",
        ),
        (104, "[,]", "[,]", "[,]", "[,]", "[,]", "[,]", "[,]"),
        (
            105,
            "[''2012-01-02'', ''2012-01-02'')",
            "[0.1, 0.1)",
            "[''2010-01-01 14:30'', ''2010-01-01 14:30'')",
            "[''2010-01-01 14:30:00+05'', ''2010-01-01 06:30:00-03'')",
            "[1, 1)",
            "[10, 10)",
            "[0.5, 0.5)",
        ),
    ];
    for (id, d, n, ts, tz, i4, i8, f) in rows {
        // The values already hold `''`: a quote inside the SQL text, exactly as Rails writes them.
        let sql = format!(
            "INSERT INTO postgresql_ranges (id, date_range, num_range, ts_range, tstz_range, int4_range, int8_range, float_range) \
             VALUES ({id}, '{d}', '{n}', '{ts}', '{tz}', '{i4}', '{i8}', '{f}')"
        );
        raw::execute(&sql)
            .run()
            .on(m.db())
            .await
            .unwrap_or_else(|e| panic!("{sql}: {e}"));
    }
    m
}

async fn row(m: &Mig, id: i64) -> PostgresqlRange {
    PostgresqlRange::find(Id::new(id)).on(m.db()).await.unwrap()
}

async fn five(m: &Mig) -> [PostgresqlRange; 5] {
    [
        row(m, 101).await,
        row(m, 102).await,
        row(m, 103).await,
        row(m, 104).await,
        row(m, 105).await,
    ]
}

#[tokio::test]
async fn adapters__postgresql__range__test_data_type_of_range_types() {
    if rails_skipped() {
        return;
    }
    let m = setup().await;
    for (key, col) in [
        ("L106", "date_range"),
        ("L107", "num_range"),
        ("L108", "ts_range"),
        ("L109", "tstz_range"),
        ("L110", "int4_range"),
        ("L111", "int8_range"),
    ] {
        let c = m
            .db()
            .schema()
            .column("postgresql_ranges", col)
            .await
            .unwrap()
            .unwrap();
        check(key, &json!({"__sym": c.sql_type}));
    }
}

#[tokio::test]
async fn adapters__postgresql__range__test_int4range_values() {
    if rails_skipped() {
        return;
    }
    let m = setup().await;
    let r = five(&m).await;
    for (i, key) in ["L115", "L116", "L117", "L118", "L119"]
        .into_iter()
        .enumerate()
    {
        check(key, &rj(&r[i].int4_range, Open::Float));
    }
}

#[tokio::test]
async fn adapters__postgresql__range__test_int8range_values() {
    if rails_skipped() {
        return;
    }
    let m = setup().await;
    let r = five(&m).await;
    for (i, key) in ["L123", "L124", "L125", "L126", "L127"]
        .into_iter()
        .enumerate()
    {
        check(key, &rj(&r[i].int8_range, Open::Float));
    }
}

#[tokio::test]
async fn adapters__postgresql__range__test_daterange_values() {
    if rails_skipped() {
        return;
    }
    let m = setup().await;
    let r = five(&m).await;
    for (i, key) in ["L131", "L132", "L133", "L134", "L135"]
        .into_iter()
        .enumerate()
    {
        check(key, &rj(&r[i].date_range, Open::Float));
    }
}

#[tokio::test]
async fn adapters__postgresql__range__test_numrange_values() {
    if rails_skipped() {
        return;
    }
    let m = setup().await;
    let r = five(&m).await;
    for (i, key) in ["L139", "L140", "L141", "L142", "L143"]
        .into_iter()
        .enumerate()
    {
        check(key, &rj(&r[i].num_range, Open::Decimal));
    }
}

#[tokio::test]
async fn adapters__postgresql__range__test_tsrange_values() {
    if rails_skipped() {
        return;
    }
    let m = setup().await;
    let r = five(&m).await;
    for (i, key) in ["L148", "L149", "L150", "L151", "L152"]
        .into_iter()
        .enumerate()
    {
        check(key, &rj(&r[i].ts_range, Open::Nil));
    }
}

#[tokio::test]
async fn adapters__postgresql__range__test_tstzrange_values() {
    if rails_skipped() {
        return;
    }
    let m = setup().await;
    let r = five(&m).await;
    for (i, key) in ["L156", "L157", "L158", "L159", "L160"]
        .into_iter()
        .enumerate()
    {
        check(key, &rj(&r[i].tstz_range, Open::Nil));
    }
}

#[tokio::test]
async fn adapters__postgresql__range__test_custom_range_values() {
    if rails_skipped() {
        return;
    }
    let m = setup().await;
    let r = five(&m).await;
    for (i, key) in ["L164", "L165", "L166", "L167", "L168"]
        .into_iter()
        .enumerate()
    {
        check(
            key,
            &rj(&r[i].float_range.as_ref().map(map_custom), Open::Float),
        );
    }
}

/// A `floatrange` as a range of floats.
fn map_custom(r: &PgRange<CustomRange<FloatRange>>) -> PgRange<f64> {
    match r {
        PgRange::Empty => PgRange::Empty,
        PgRange::Bounded { lower, upper } => {
            let m = |b: &std::ops::Bound<CustomRange<FloatRange>>| match b {
                Included(v) => Included(v.0),
                Excluded(v) => Excluded(v.0),
                Unbounded => Unbounded,
            };
            PgRange::Bounded {
                lower: m(lower),
                upper: m(upper),
            }
        }
    }
}

// ---- writes --------------------------------------------------------------------------------

/// The Ruby range a test assigned: `[begin, end, exclude_end]`.
#[allow(
    clippy::needless_pass_by_value,
    reason = "every caller passes a temporary it no longer needs"
)]
fn rv(begin: Value, end: Value, exclude_end: bool) -> Value {
    json!({"__range": [begin, end, exclude_end]})
}

/// `round_trip(@new_range, attr, value)`: a new row with `value`, saved, read again.
macro_rules! new_row {
    ($m:expr, $col:ident, $value:expr) => {{
        let made = PostgresqlRange::new()
            .set(PostgresqlRange::$col, $value)
            .create()
            .on($m.db())
            .await
            .unwrap();
        PostgresqlRange::find(made.id).on($m.db()).await.unwrap()
    }};
}

/// `round_trip(@first_range, attr, value)`: row 101 changed to `value`, saved, read again.
macro_rules! first_row {
    ($m:expr, $col:ident, $value:expr) => {{
        row(&$m, 101)
            .await
            .change()
            .set(PostgresqlRange::$col, $value)
            .update()
            .on($m.db())
            .await
            .unwrap();
        row(&$m, 101).await
    }};
}

#[tokio::test]
async fn adapters__postgresql__range__test_create_tstzrange() {
    if rails_skipped() {
        return;
    }
    let m = setup().await;
    // `Time.parse("2010-01-01 14:30:00 +0100")...Time.parse("2011-02-02 14:30:00 CDT")`
    let v = half(utc(2010, 1, 1, 13, 30, 0, 0), utc(2011, 2, 2, 19, 30, 0, 0));
    let back = new_row!(m, tstz_range, v.clone());
    let ruby = rv(v_lo(&v), v_hi(&v), true);
    check("L263", &rt(&v, ruby.clone(), &back.tstz_range, Open::Nil));
    check("L264", &rt(&v, ruby, &back.tstz_range, Open::Nil));
}

fn v_lo<T: Ser>(r: &PgRange<T>) -> Value {
    match r {
        PgRange::Bounded {
            lower: Included(v), ..
        } => v.ser(),
        _ => Value::Null,
    }
}
fn v_hi<T: Ser>(r: &PgRange<T>) -> Value {
    match r {
        PgRange::Bounded {
            upper: Included(v) | Excluded(v),
            ..
        } => v.ser(),
        _ => Value::Null,
    }
}

#[tokio::test]
async fn adapters__postgresql__range__test_create_tstzrange_preserve_usec() {
    if rails_skipped() {
        return;
    }
    let m = setup().await;
    let v = half(
        utc(2010, 1, 1, 13, 30, 0, 670_277),
        utc(2011, 2, 2, 19, 30, 0, 745_125),
    );
    let back = new_row!(m, tstz_range, v.clone());
    let ruby = rv(v_lo(&v), v_hi(&v), true);
    check("L405", &rt(&v, ruby.clone(), &back.tstz_range, Open::Nil));
    check("L406", &rt(&v, ruby, &back.tstz_range, Open::Nil));
}

#[tokio::test]
async fn adapters__postgresql__range__test_update_tstzrange() {
    if rails_skipped() {
        return;
    }
    let m = setup().await;
    let v = half(utc(2010, 1, 1, 19, 30, 0, 0), utc(2011, 2, 2, 14, 30, 0, 0));
    let back = first_row!(m, tstz_range, v.clone());
    check(
        "L741",
        &rt(
            &v,
            rv(v_lo(&v), v_hi(&v), true),
            &back.tstz_range,
            Open::Nil,
        ),
    );
    let same = utc(2010, 1, 1, 13, 30, 0, 0);
    let back = first_row!(m, tstz_range, half(same, same));
    check("L746", &rj(&back.tstz_range, Open::Nil));
}

#[tokio::test]
async fn adapters__postgresql__range__test_update_tstzrange_preserve_usec() {
    if rails_skipped() {
        return;
    }
    let m = setup().await;
    let v = half(
        utc(2010, 1, 1, 19, 30, 0, 245_124),
        utc(2011, 2, 2, 14, 30, 0, 451_274),
    );
    let back = first_row!(m, tstz_range, v.clone());
    check(
        "L741",
        &rt(
            &v,
            rv(v_lo(&v), v_hi(&v), true),
            &back.tstz_range,
            Open::Nil,
        ),
    );
    let same = utc(2010, 1, 1, 13, 30, 0, 245_124);
    let back = first_row!(m, tstz_range, half(same, same));
    check("L746", &rj(&back.tstz_range, Open::Nil));
}

#[tokio::test]
async fn adapters__postgresql__range__test_escaped_tstzrange() {
    if rails_skipped() {
        return;
    }
    let m = setup().await;
    // `Time.parse("-1000-01-01 14:30:00 CDT")...Time.parse("2020-02-02 14:30:00 CET")`
    let v = half(
        utc(-1000, 1, 1, 19, 30, 0, 0),
        utc(2020, 2, 2, 14, 30, 0, 0),
    );
    let back = first_row!(m, tstz_range, v.clone());
    check(
        "L741",
        &rt(
            &v,
            rv(v_lo(&v), v_hi(&v), true),
            &back.tstz_range,
            Open::Nil,
        ),
    );
}

#[tokio::test]
async fn adapters__postgresql__range__test_unbounded_tstzrange() {
    if rails_skipped() {
        return;
    }
    let m = setup().await;
    let t = utc(2010, 1, 1, 19, 30, 0, 0);
    let endless = PgRange::new(Included(t), Unbounded);
    let back = first_row!(m, tstz_range, endless.clone());
    check(
        "L741",
        &rt(
            &endless,
            rv(t.ser(), Value::Null, true),
            &back.tstz_range,
            Open::Nil,
        ),
    );
    let beginless = PgRange::new(Unbounded, Included(t));
    let back = first_row!(m, tstz_range, beginless.clone());
    check(
        "L741",
        &rt(
            &beginless,
            rv(Value::Null, t.ser(), false),
            &back.tstz_range,
            Open::Nil,
        ),
    );
}

#[tokio::test]
async fn adapters__postgresql__range__test_create_tsrange() {
    if rails_skipped() {
        return;
    }
    let m = setup().await;
    let v = half(
        naive(2010, 1, 1, 14, 30, 0, 0),
        naive(2011, 2, 2, 14, 30, 0, 0),
    );
    let back = new_row!(m, ts_range, v.clone());
    check(
        "L741",
        &rt(&v, rv(v_lo(&v), v_hi(&v), true), &back.ts_range, Open::Nil),
    );
}

#[tokio::test]
async fn adapters__postgresql__range__test_update_tsrange() {
    if rails_skipped() {
        return;
    }
    let m = setup().await;
    let v = half(
        naive(2010, 1, 1, 14, 30, 0, 0),
        naive(2011, 2, 2, 14, 30, 0, 0),
    );
    let back = first_row!(m, ts_range, v.clone());
    check(
        "L741",
        &rt(&v, rv(v_lo(&v), v_hi(&v), true), &back.ts_range, Open::Nil),
    );
    let same = naive(2010, 1, 1, 14, 30, 0, 0);
    let back = first_row!(m, ts_range, half(same, same));
    check("L746", &rj(&back.ts_range, Open::Nil));
}

#[tokio::test]
async fn adapters__postgresql__range__test_escaped_tsrange() {
    if rails_skipped() {
        return;
    }
    let m = setup().await;
    let v = half(
        naive(-1000, 1, 1, 14, 30, 0, 0),
        naive(2020, 2, 2, 14, 30, 0, 0),
    );
    let back = first_row!(m, ts_range, v.clone());
    check(
        "L741",
        &rt(&v, rv(v_lo(&v), v_hi(&v), true), &back.ts_range, Open::Nil),
    );
}

#[tokio::test]
async fn adapters__postgresql__range__test_unbounded_tsrange() {
    if rails_skipped() {
        return;
    }
    let m = setup().await;
    let t = naive(2010, 1, 1, 14, 30, 0, 0);
    // `time..nil`, `time...nil`, `nil..time`, `nil...time`: PostgreSQL keeps one range for each pair.
    for (assigned, ruby) in [
        (
            PgRange::new(Included(t), Unbounded),
            rv(t.ser(), Value::Null, false),
        ),
        (
            PgRange::new(Included(t), Unbounded),
            rv(t.ser(), Value::Null, true),
        ),
        (
            PgRange::new(Unbounded, Included(t)),
            rv(Value::Null, t.ser(), false),
        ),
        (
            PgRange::new(Unbounded, Excluded(t)),
            rv(Value::Null, t.ser(), true),
        ),
    ] {
        let back = first_row!(m, ts_range, assigned.clone());
        check("L741", &rt(&assigned, ruby, &back.ts_range, Open::Nil));
    }
}

#[tokio::test]
async fn adapters__postgresql__range__test_create_tsrange_preserve_usec() {
    if rails_skipped() {
        return;
    }
    let m = setup().await;
    let v = half(
        naive(2010, 1, 1, 14, 30, 0, 125_435),
        naive(2011, 2, 2, 14, 30, 0, 225_435),
    );
    let back = new_row!(m, ts_range, v.clone());
    check(
        "L741",
        &rt(&v, rv(v_lo(&v), v_hi(&v), true), &back.ts_range, Open::Nil),
    );
}

#[tokio::test]
async fn adapters__postgresql__range__test_update_tsrange_preserve_usec() {
    if rails_skipped() {
        return;
    }
    let m = setup().await;
    let v = half(
        naive(2010, 1, 1, 14, 30, 0, 142_432),
        naive(2011, 2, 2, 14, 30, 0, 224_242),
    );
    let back = first_row!(m, ts_range, v.clone());
    check(
        "L741",
        &rt(&v, rv(v_lo(&v), v_hi(&v), true), &back.ts_range, Open::Nil),
    );
    let same = naive(2010, 1, 1, 14, 30, 0, 142_432);
    let back = first_row!(m, ts_range, half(same, same));
    check("L746", &rj(&back.ts_range, Open::Nil));
}

#[tokio::test]
async fn adapters__postgresql__range__test_create_numrange() {
    if rails_skipped() {
        return;
    }
    let m = setup().await;
    let v = half(dec("0.5"), dec("1"));
    let back = new_row!(m, num_range, v.clone());
    check(
        "L741",
        &rt(
            &v,
            rv(v_lo(&v), v_hi(&v), true),
            &back.num_range,
            Open::Decimal,
        ),
    );
}

#[tokio::test]
async fn adapters__postgresql__range__test_update_numrange() {
    if rails_skipped() {
        return;
    }
    let m = setup().await;
    let v = half(dec("0.5"), dec("1"));
    let back = first_row!(m, num_range, v.clone());
    check(
        "L741",
        &rt(
            &v,
            rv(v_lo(&v), v_hi(&v), true),
            &back.num_range,
            Open::Decimal,
        ),
    );
    let back = first_row!(m, num_range, half(dec("0.5"), dec("0.5")));
    check("L746", &rj(&back.num_range, Open::Decimal));
}

#[tokio::test]
async fn adapters__postgresql__range__test_create_daterange() {
    if rails_skipped() {
        return;
    }
    let m = setup().await;
    let v = half(date(2012, 1, 1), date(2013, 1, 1));
    let back = new_row!(m, date_range, v.clone());
    check(
        "L741",
        &rt(
            &v,
            rv(v_lo(&v), v_hi(&v), true),
            &back.date_range,
            Open::Float,
        ),
    );
}

#[tokio::test]
async fn adapters__postgresql__range__test_update_daterange() {
    if rails_skipped() {
        return;
    }
    let m = setup().await;
    let v = half(date(2012, 2, 3), date(2012, 2, 10));
    let back = first_row!(m, date_range, v.clone());
    check(
        "L741",
        &rt(
            &v,
            rv(v_lo(&v), v_hi(&v), true),
            &back.date_range,
            Open::Float,
        ),
    );
    let back = first_row!(m, date_range, half(date(2012, 2, 3), date(2012, 2, 3)));
    check("L746", &rj(&back.date_range, Open::Float));
}

#[tokio::test]
async fn adapters__postgresql__range__test_create_int4range() {
    if rails_skipped() {
        return;
    }
    let m = setup().await;
    let v = half(3, 50);
    let back = new_row!(m, int4_range, v.clone());
    check(
        "L741",
        &rt(
            &v,
            rv(v_lo(&v), v_hi(&v), true),
            &back.int4_range,
            Open::Float,
        ),
    );
}

#[tokio::test]
async fn adapters__postgresql__range__test_update_int4range() {
    if rails_skipped() {
        return;
    }
    let m = setup().await;
    let v = half(6, 10);
    let back = first_row!(m, int4_range, v.clone());
    check(
        "L741",
        &rt(
            &v,
            rv(v_lo(&v), v_hi(&v), true),
            &back.int4_range,
            Open::Float,
        ),
    );
    let back = first_row!(m, int4_range, half(3, 3));
    check("L746", &rj(&back.int4_range, Open::Float));
}

#[tokio::test]
async fn adapters__postgresql__range__test_create_int8range() {
    if rails_skipped() {
        return;
    }
    let m = setup().await;
    let v = half(30_i64, 50);
    let back = new_row!(m, int8_range, v.clone());
    check(
        "L741",
        &rt(
            &v,
            rv(v_lo(&v), v_hi(&v), true),
            &back.int8_range,
            Open::Float,
        ),
    );
}

#[tokio::test]
async fn adapters__postgresql__range__test_update_int8range() {
    if rails_skipped() {
        return;
    }
    let m = setup().await;
    let v = half(60_000_i64, 10_000_000);
    let back = first_row!(m, int8_range, v.clone());
    check(
        "L741",
        &rt(
            &v,
            rv(v_lo(&v), v_hi(&v), true),
            &back.int8_range,
            Open::Float,
        ),
    );
    let back = first_row!(m, int8_range, half(39_999_i64, 39_999));
    check("L746", &rj(&back.int8_range, Open::Float));
}

// ---- queries and text bounds ------------------------------------------------------------------

/// A record as the oracle writes it. `ts_ranges` / `tstz_ranges` (array columns) are not part of this model, and no
/// row here sets them.
fn record_json(r: &PostgresqlRange) -> Value {
    json!({"__record": "PostgresqlRange", "attributes": {
        "id": r.id.ser(),
        "date_range": rj(&r.date_range, Open::Float),
        "num_range": rj(&r.num_range, Open::Decimal),
        "ts_range": rj(&r.ts_range, Open::Nil),
        "ts_ranges": Value::Null,
        "tstz_range": rj(&r.tstz_range, Open::Nil),
        "tstz_ranges": Value::Null,
        "int4_range": rj(&r.int4_range, Open::Float),
        "int8_range": rj(&r.int8_range, Open::Float),
        "float_range": rj(&r.float_range.as_ref().map(map_custom), Open::Float),
        "string_range": rj(&r.string_range.as_ref().map(map_string), Open::Nil),
    }})
}

fn map_string(r: &PgRange<CustomRange<StringRange>>) -> PgRange<String> {
    match r {
        PgRange::Empty => PgRange::Empty,
        PgRange::Bounded { lower, upper } => {
            let m = |b: &std::ops::Bound<CustomRange<StringRange>>| match b {
                Included(v) => Included(v.0.clone()),
                Excluded(v) => Excluded(v.0.clone()),
                Unbounded => Unbounded,
            };
            PgRange::Bounded {
                lower: m(lower),
                upper: m(upper),
            }
        }
    }
}

/// `assert_raises(ArgumentError) { PostgresqlRange.create!(column: text) }`: the text is read as a range when it is
/// given to the column, and one with an excluded begin is refused there, before any statement.
#[track_caller]
fn excluded_begin<T: RangeBound>(key: &str, text: &str) {
    let refused = text
        .parse::<PgRange<T>>()
        .err()
        .is_some_and(|e| e.kind == "range with an excluded lower bound" && e.input == text);
    check_held(key, &["assert_raises"], refused);
}

#[tokio::test]
async fn adapters__postgresql__range__test_exclude_beginning_for_subtypes_without_succ_method_is_not_supported(
) {
    if rails_skipped() {
        return;
    }
    let _m = setup().await;
    excluded_begin::<Decimal>("L496", "(0.1, 0.2]");
    excluded_begin::<CustomRange<FloatRange>>("L497", "(0.5, 0.7]");
    excluded_begin::<i32>("L498", "(1, 10]");
    excluded_begin::<i64>("L499", "(10, 100]");
    excluded_begin::<NaiveDate>("L500", "(''2012-01-02'', ''2012-01-04'']");
    excluded_begin::<NaiveDateTime>("L501", "(''2010-01-01 14:30'', ''2011-01-01 14:30'']");
    excluded_begin::<Ts>(
        "L502",
        "(''2010-01-01 14:30:00+05'', ''2011-01-01 14:30:00-03'']",
    );
}

#[tokio::test]
async fn adapters__postgresql__range__test_where_by_attribute_with_range() {
    if rails_skipped() {
        return;
    }
    let m = setup().await;
    // `1..100` is stored as `[1, 101)`
    let range = PgRange::new(Included(1), Included(100));
    let _record = PostgresqlRange::new()
        .set(PostgresqlRange::int4_range, range.clone())
        .create()
        .on(m.db())
        .await
        .unwrap();
    let found = PostgresqlRange::filter(PostgresqlRange::int4_range.eq(range))
        .take()
        .on(m.db())
        .await
        .unwrap()
        .unwrap();
    check("L508", &record_json(&found));
}

#[tokio::test]
async fn adapters__postgresql__range__test_where_by_attribute_with_range_in_array() {
    if rails_skipped() {
        return;
    }
    let m = setup().await;
    let range = PgRange::new(Included(1), Included(100));
    let _record = PostgresqlRange::new()
        .set(PostgresqlRange::int4_range, range.clone())
        .create()
        .on(m.db())
        .await
        .unwrap();
    let found = PostgresqlRange::filter(PostgresqlRange::int4_range.in_list([range]))
        .take()
        .on(m.db())
        .await
        .unwrap()
        .unwrap();
    check("L514", &record_json(&found));
}

#[tokio::test]
async fn adapters__postgresql__range__test_update_all_with_ranges() {
    if rails_skipped() {
        return;
    }
    let m = setup().await;
    PostgresqlRange::new().create().on(m.db()).await.unwrap();
    PostgresqlRange::filter(PostgresqlRange::id.ne(Id::new(0)))
        .change()
        .set(
            PostgresqlRange::int8_range,
            PgRange::new(Included(1_i64), Included(100)),
        )
        .update_all()
        .on(m.db())
        .await
        .unwrap();
    let first = PostgresqlRange::query()
        .first()
        .on(m.db())
        .await
        .unwrap()
        .unwrap();
    check("L522", &rj(&first.int8_range, Open::Float));
}

#[tokio::test]
async fn adapters__postgresql__range__test_ranges_correctly_escape_input() {
    if rails_skipped() {
        return;
    }
    let m = setup().await;
    // Rails casts the text to the integer range `-1..0`. An `int8range` column takes integers only, so the
    // text goes to the range of strings, whose bounds are written as they are.
    let hostile = "-1,2]'; DROP TABLE postgresql_ranges; --";
    PostgresqlRange::query()
        .all_rows()
        .change()
        .set(
            PostgresqlRange::string_range,
            PgRange::new(
                Included(CustomRange(hostile.to_owned())),
                Included(CustomRange("a".to_owned())),
            ),
        )
        .update_all()
        .on(m.db())
        .await
        .unwrap();
    let first = PostgresqlRange::query().first().on(m.db()).await;
    let kept = first.is_ok_and(|r| {
        r.and_then(|r| r.string_range.as_ref().map(map_string))
            == Some(PgRange::new(
                Included(hostile.to_owned()),
                Included("a".to_owned()),
            ))
    });
    check_holds("L529", kept);
}

#[tokio::test]
async fn adapters__postgresql__range__test_empty_string_range_values() {
    if known_gap(OracleDialect::Postgres, "range-empty-text-is-empty") {
        return;
    }
    if rails_skipped() {
        return;
    }
    let m = setup().await;
    let made = PostgresqlRange::new()
        .set(
            PostgresqlRange::int4_range,
            "".parse::<PgRange<i32>>().unwrap(),
        )
        .set(
            PostgresqlRange::int8_range,
            "".parse::<PgRange<i64>>().unwrap(),
        )
        .set(
            PostgresqlRange::float_range,
            "".parse::<PgRange<CustomRange<FloatRange>>>().unwrap(),
        )
        .create()
        .on(m.db())
        .await
        .unwrap();
    let back = row(&m, made.id.into_inner()).await;
    // What the row holds, not `rj`, which shows an empty range as nil.
    check("L649", &back.int4_range.map(|r| format!("{r:?}")));
    check("L650", &back.int8_range.map(|r| format!("{r:?}")));
    check(
        "L651",
        &back.float_range.map(|r| format!("{:?}", map_custom(&r))),
    );
}

#[tokio::test]
async fn adapters__postgresql__range__test_endless_range_values() {
    if rails_skipped() {
        return;
    }
    let m = setup().await;
    let made = PostgresqlRange::new()
        .set(
            PostgresqlRange::int4_range,
            PgRange::new(Included(1), Unbounded),
        )
        .set(
            PostgresqlRange::int8_range,
            PgRange::new(Included(10_i64), Unbounded),
        )
        .set(
            PostgresqlRange::float_range,
            PgRange::new(Included(CustomRange(0.5)), Unbounded),
        )
        .create()
        .on(m.db())
        .await
        .unwrap();
    let back = row(&m, made.id.into_inner()).await;
    check("L635", &rj(&back.int4_range, Open::Float));
    check("L636", &rj(&back.int8_range, Open::Float));
    check(
        "L637",
        &rj(&back.float_range.as_ref().map(map_custom), Open::Float),
    );
}

#[tokio::test]
async fn adapters__postgresql__range__test_infinity_values() {
    if rails_skipped() {
        return;
    }
    if known_gap(OracleDialect::Postgres, "float-range-infinity-bound") {
        return;
    }
    let m = setup().await;
    // `1..Float::INFINITY` on an integer range is the endless range (an integer has no infinity);
    // `-Float::INFINITY..0` is beginless.
    PostgresqlRange::new()
        .set(
            PostgresqlRange::int4_range,
            PgRange::new(Included(1), Unbounded),
        )
        .set(
            PostgresqlRange::int8_range,
            PgRange::new(Unbounded, Included(0_i64)),
        )
        .set(
            PostgresqlRange::float_range,
            PgRange::new(
                Included(CustomRange(f64::NEG_INFINITY)),
                Included(CustomRange(f64::INFINITY)),
            ),
        )
        .create()
        .on(m.db())
        .await
        .unwrap();
    let back = PostgresqlRange::first().on(m.db()).await.unwrap().unwrap();
    check("L621", &rj(&back.int4_range, Open::Float));
    check("L622", &rj(&back.int8_range, Open::Float));
    check(
        "L623",
        &rj(&back.float_range.as_ref().map(map_custom), Open::Float),
    );
}

/// `INSERT INTO postgresql_ranges (id, string_range) VALUES (<id>, <sql>)`, then `find(id).string_range`.
async fn string_range(m: &Mig, id: i64, value_sql: &str) -> Option<PgRange<String>> {
    raw::execute(&format!(
        "INSERT INTO postgresql_ranges (id, string_range) VALUES ({id}, {value_sql})"
    ))
    .run()
    .on(m.db())
    .await
    .unwrap_or_else(|e| panic!("{value_sql}: {e}"));
    row(m, id).await.string_range.as_ref().map(map_string)
}

#[tokio::test]
async fn adapters__postgresql__range__test_ranges_correctly_unescape_output() {
    if rails_skipped() {
        return;
    }
    let m = setup().await;
    let r = string_range(&m, 106, r#"'["ca""t","do\\g")'"#).await;
    check("L541", &rj(&r, Open::Nil));
}

#[tokio::test]
async fn adapters__postgresql__range__test_ranges_correctly_parse_quoted_bounds_with_commas() {
    if rails_skipped() {
        return;
    }
    let m = setup().await;
    let r = string_range(&m, 107, r#"'["a,b","c,d")'"#).await;
    check("L551", &rj(&r, Open::Nil));
}

#[tokio::test]
async fn adapters__postgresql__range__test_ranges_parse_quoted_bounds_with_commas_quotes_and_backslashes(
) {
    if rails_skipped() {
        return;
    }
    let m = setup().await;
    let r = string_range(&m, 108, r#"'["a,""b","c\\,d")'"#).await;
    check("L562", &rj(&r, Open::Nil));
}

#[tokio::test]
async fn adapters__postgresql__range__test_ranges_parse_partially_quoted_bounds_with_commas() {
    if rails_skipped() {
        return;
    }
    let m = setup().await;
    let r = string_range(&m, 109, r#"'["x,y",z)'"#).await;
    check("L573", &rj(&r, Open::Nil));
}

#[tokio::test]
async fn adapters__postgresql__range__test_ranges_parse_open_bounds_with_commas() {
    if rails_skipped() {
        return;
    }
    let m = setup().await;
    let endless = string_range(&m, 110, r#"'["a,b",)'"#).await;
    check("L582", &rj(&endless, Open::Nil));
    let beginless = string_range(&m, 111, r#"'[,"c,d")'"#).await;
    check("L589", &rj(&beginless, Open::Nil));
}

#[tokio::test]
async fn adapters__postgresql__range__test_ranges_parse_bounds_containing_newlines() {
    if rails_skipped() {
        return;
    }
    let m = setup().await;
    let r = string_range(
        &m,
        112,
        "stringrange('a' || chr(10) || 'b', 'c' || chr(10) || 'd', '[)')",
    )
    .await;
    check("L600", &rj(&r, Open::Nil));
}

#[tokio::test]
async fn adapters__postgresql__range__test_ranges_parse_empty_string_bounds() {
    if rails_skipped() {
        return;
    }
    let m = setup().await;
    let r = string_range(&m, 113, r#"'["","z")'"#).await;
    check("L611", &rj(&r, Open::Nil));
}
