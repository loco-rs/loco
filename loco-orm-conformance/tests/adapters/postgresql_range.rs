//! `adapters/postgresql/range_test.rb` (`pg-range`): every range type read back from a row, the
//! round trips through `save` and `reload`, escaping and parsing of text bounds, and the schema
//! literals. The five rows `setup` inserts are the ones the Rails test inserts; ranges are shown
//! the way Rails shows its Ruby `Range`s (`{"__range": [begin, end, exclude_end]}`), with the
//! quirks of each type: integer, date and float ranges report `Float::INFINITY` for an open end,
//! numeric ones `BigDecimal("Infinity")`, time ranges `nil` (and infinity when both ends are open),
//! and custom ranges `nil` for a string subtype.
use std::ops::Bound;

use loco_orm::migrate::ColType;
use loco_orm::pg::{CustomRange, CustomRangeType, PgRange};
use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::reflect::Reflect;
use loco_orm_conformance::mig::{Mig, Sym};
use loco_orm_conformance::oracle::{check_holds, rails_skipped};
use loco_orm_conformance::prelude::*;
use serde_json::{json, Value};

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

type Floats = PgRange<CustomRange<FloatRange>>;
type Strings = PgRange<CustomRange<StringRange>>;

/// `PostgresqlRange`: `postgresql_ranges`.
#[model(table = "postgresql_ranges")]
pub struct PostgresqlRange {
    #[key]
    pub id: i64,
    pub date_range: Option<PgRange<Date>>,
    pub num_range: Option<PgRange<Decimal>>,
    pub ts_range: Option<PgRange<NaiveDateTime>>,
    pub ts_ranges: Option<Vec<PgRange<NaiveDateTime>>>,
    pub tstz_range: Option<PgRange<Timestamp>>,
    pub tstz_ranges: Option<Vec<PgRange<Timestamp>>>,
    pub int4_range: Option<PgRange<i32>>,
    pub int8_range: Option<PgRange<i64>>,
    pub float_range: Option<Floats>,
    pub string_range: Option<Strings>,
}

// ---- how Rails shows a range ----------------------------------------------------------

#[derive(Clone, Copy)]
enum Open {
    /// Integer, date and float ranges: `-Float::INFINITY` / `Float::INFINITY`.
    Float,
    /// `numrange`: `BigDecimal("-Infinity")` / `BigDecimal("Infinity")`.
    Decimal,
    /// `tsrange` and `tstzrange`: `nil`, infinity only when both ends are open.
    Time,
    /// A string subtype: `nil`.
    Nil,
}

fn inf(positive: bool) -> Value {
    if positive {
        f64::INFINITY.ser()
    } else {
        f64::NEG_INFINITY.ser()
    }
}

fn dec_inf(positive: bool) -> Value {
    json!({ "__decimal": if positive { "Infinity" } else { "-Infinity" } })
}

fn rng<T>(r: &Option<PgRange<T>>, item: impl Fn(&T) -> Value, open: Open) -> Value {
    rng_flag(r, item, open, None)
}

/// [`rng`], with `exclude_end` taken from `flag` when the range has an open end: PostgreSQL
/// prints `[t,)` whether the range was written `[t,]` or `[t,)`, but Rails keeps showing the
/// `exclude_end?` it assigned for a time range with an open end (`test_unbounded_tsrange`).
fn rng_flag<T>(
    r: &Option<PgRange<T>>,
    item: impl Fn(&T) -> Value,
    open: Open,
    flag: Option<bool>,
) -> Value {
    let Some(PgRange::Bounded { lower, upper }) = r else {
        return Value::Null;
    };
    let bound = |b: &Bound<T>| match b {
        Bound::Included(v) | Bound::Excluded(v) => Some(item(v)),
        Bound::Unbounded => None,
    };
    let (lo, hi) = (bound(lower), bound(upper));
    let exclusive = match flag {
        Some(f) if lo.is_none() || hi.is_none() => f,
        _ => !matches!(upper, Bound::Included(_)),
    };
    let both_open = lo.is_none() && hi.is_none();
    let fill = |v: Option<Value>, positive: bool| {
        v.unwrap_or_else(|| match open {
            Open::Float => inf(positive),
            Open::Decimal => dec_inf(positive),
            Open::Time if both_open => inf(positive),
            Open::Time | Open::Nil => Value::Null,
        })
    };
    json!({ "__range": [fill(lo.clone(), false), fill(hi.clone(), true), exclusive] })
}

fn rec(r: &PostgresqlRange) -> Value {
    rec_flags(r, None, None)
}

/// [`rec`] with the `exclude_end?` Rails keeps for an open-ended `ts_range` / `tstz_range`.
fn rec_flags(r: &PostgresqlRange, ts: Option<bool>, tstz: Option<bool>) -> Value {
    json!({ "__record": "PostgresqlRange", "attributes": {
        "id": r.id,
        "date_range": rng(&r.date_range, |v| v.ser(), Open::Float),
        "num_range": rng(&r.num_range, |v| v.ser(), Open::Decimal),
        "ts_range": rng_flag(&r.ts_range, |v| v.ser(), Open::Time, ts),
        "ts_ranges": r.ts_ranges.as_ref().map_or(Value::Null, |a| Value::Array(
            a.iter().map(|x| rng(&Some(x.clone()), |v| v.ser(), Open::Time)).collect())),
        "tstz_range": rng_flag(&r.tstz_range, |v| v.ser(), Open::Time, tstz),
        "tstz_ranges": r.tstz_ranges.as_ref().map_or(Value::Null, |a| Value::Array(
            a.iter().map(|x| rng(&Some(x.clone()), |v| v.ser(), Open::Time)).collect())),
        "int4_range": rng(&r.int4_range, |v| v.ser(), Open::Float),
        "int8_range": rng(&r.int8_range, |v| v.ser(), Open::Float),
        "float_range": rng(&r.float_range, |v| v.0.ser(), Open::Float),
        "string_range": rng(&r.string_range, |v| v.0.ser(), Open::Nil),
    }})
}

// ---- setup ----------------------------------------------------------------------------------

async fn sql(m: &Mig, text: &str) {
    m.execute(text)
        .await
        .unwrap_or_else(|e| panic!("{text}: {e}"));
}

#[allow(clippy::too_many_arguments)]
async fn insert_range(
    m: &Mig,
    id: i32,
    date: &str,
    num: &str,
    ts: &str,
    tstz: &str,
    int4: &str,
    int8: &str,
    float: &str,
) {
    sql(
        m,
        &format!(
            "INSERT INTO postgresql_ranges (id, date_range, num_range, ts_range, tstz_range, \
             int4_range, int8_range, float_range) VALUES ({id}, '{date}', '{num}', '{ts}', \
             '{tstz}', '{int4}', '{int8}', '{float}')"
        ),
    )
    .await;
}

/// `setup`: the two custom types, the table and the five rows 101..105.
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
            t.array("ts_ranges", |e| {
                e.tsrange();
            })
            .null();
            t.tstzrange("tstz_range").null();
            t.array("tstz_ranges", |e| {
                e.tstzrange();
            })
            .null();
            t.int4range("int4_range").null();
            t.int8range("int8_range").null();
        });
        s.add_column("postgresql_ranges", "float_range", |c| {
            c.composite("floatrange").null();
        });
        s.add_column("postgresql_ranges", "string_range", |c| {
            c.composite("stringrange").null();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("setup: {e}"));
    insert_range(&m, 101, "[2012-01-02, 2012-01-04]", "[0.1, 0.2]", "[2010-01-01 14:30, 2011-01-01 14:30]",
        "[2010-01-01 14:30:00+05, 2011-01-01 14:30:00-03]", "[1, 10]", "[10, 100]", "[0.5, 0.7]").await;
    insert_range(&m, 102, "[2012-01-02, 2012-01-04)", "[0.1, 0.2)", "[2010-01-01 14:30, 2011-01-01 14:30)",
        "[2010-01-01 14:30:00+05, 2011-01-01 14:30:00-03)", "[1, 10)", "[10, 100)", "[0.5, 0.7)").await;
    insert_range(&m, 103, "[2012-01-02,]", "[0.1,]", "[2010-01-01 14:30,]", "[2010-01-01 14:30:00+05,]",
        "[1,]", "[10,]", "[0.5,]").await;
    insert_range(&m, 104, "[,]", "[,]", "[,]", "[,]", "[,]", "[,]", "[,]").await;
    insert_range(&m, 105, "[2012-01-02, 2012-01-02)", "[0.1, 0.1)", "[2010-01-01 14:30, 2010-01-01 14:30)",
        "[2010-01-01 14:30:00+05, 2010-01-01 06:30:00-03)", "[1, 1)", "[10, 10)", "[0.5, 0.5)").await;
    m
}

async fn find(m: &Mig, id: i64) -> PostgresqlRange {
    PostgresqlRange::find(id, m.db())
        .await
        .unwrap_or_else(|e| panic!("find {id}: {e}"))
}

// ---- values -----------------------------------------------------------------------------------

#[tokio::test]
async fn adapters__postgresql__range__test_data_type_of_range_types() {
    if rails_skipped() {
        return;
    }
    let m = setup().await;
    for (key, column) in [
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
            .column("postgresql_ranges", column)
            .await
            .unwrap_or_else(|e| panic!("column: {e}"))
            .unwrap_or_else(|| panic!("no column {column}"));
        // `column.type`: the range type's name.
        check(key, &Sym::new(c.sql_type.as_str()));
    }
}

/// Rows 101..105 as `[first, second, third, fourth, empty]` of one column.
async fn five<T>(m: &Mig, pick: impl Fn(&PostgresqlRange) -> T) -> Vec<T> {
    let mut out = Vec::new();
    for id in 101..=105 {
        out.push(pick(&find(m, id).await));
    }
    out
}

macro_rules! values_test {
    ($name:ident, $first:expr, $col:ident, $item:expr, $open:expr) => {
        #[tokio::test]
        async fn $name() {
            if rails_skipped() {
                return;
            }
            let m = setup().await;
            let rows = five(&m, |r| rng(&r.$col, $item, $open)).await;
            for (i, v) in rows.iter().enumerate() {
                check(&format!("L{}", $first + i), v);
            }
        }
    };
}

values_test!(adapters__postgresql__range__test_int4range_values, 115, int4_range, |v| v.ser(), Open::Float);
values_test!(adapters__postgresql__range__test_int8range_values, 123, int8_range, |v| v.ser(), Open::Float);
values_test!(adapters__postgresql__range__test_daterange_values, 131, date_range, |v| v.ser(), Open::Float);
values_test!(adapters__postgresql__range__test_numrange_values, 139, num_range, |v| v.ser(), Open::Decimal);
values_test!(adapters__postgresql__range__test_tsrange_values, 148, ts_range, |v| v.ser(), Open::Time);
values_test!(adapters__postgresql__range__test_tstzrange_values, 156, tstz_range, |v| v.ser(), Open::Time);
values_test!(adapters__postgresql__range__test_custom_range_values, 164, float_range, |v| v.0.ser(), Open::Float);

// ---- round trips ----------------------------------------------------------------------

fn ts(y: i32, mo: u32, d: u32, h: u32, mi: u32, micro: u32) -> NaiveDateTime {
    Date::from_ymd_opt(y, mo, d)
        .and_then(|d| d.and_hms_micro_opt(h, mi, 0, micro))
        .unwrap_or_default()
}

fn tz(y: i32, mo: u32, d: u32, h: u32, mi: u32, micro: u32) -> Timestamp {
    ts(y, mo, d, h, mi, micro).and_utc()
}

fn span<T>(a: T, b: T) -> PgRange<T> {
    PgRange::new(Bound::Included(a), Bound::Excluded(b))
}

/// `round_trip(range, attribute, value)`: assign, `save`, `reload`. A new record is created
/// with the value; a stored one (101) is updated. Returns the reloaded record.
macro_rules! round_trip {
    ($m:expr, new, $col:ident, $v:expr) => {{
        let saved = PostgresqlRange::new().$col(Some($v)).create($m.db()).await;
        check("L751", &saved.is_ok());
        let saved = saved.unwrap_or_else(|e| panic!("save: {e}"));
        let r = saved
            .reload($m.db())
            .await
            .unwrap_or_else(|e| panic!("reload: {e}"));
        check("L752", &rec(&r));
        r
    }};
    ($m:expr, $id:expr, $col:ident, $v:expr) => {{
        let first = find(&$m, $id).await;
        let saved = first.change().$col(Some($v)).update($m.db()).await;
        check("L751", &saved.is_ok());
        let saved = saved.unwrap_or_else(|e| panic!("save: {e}"));
        let r = saved
            .reload($m.db())
            .await
            .unwrap_or_else(|e| panic!("reload: {e}"));
        check("L752", &rec(&r));
        r
    }};
}

/// An empty range (`x...x`) round-trips to nil.
macro_rules! nil_round_trip {
    ($m:expr, $col:ident, $item:expr, $open:expr, $v:expr) => {{
        let r = round_trip!($m, 101, $col, $v);
        check("L746", &rng(&r.$col, $item, $open));
    }};
}

macro_rules! equal_round_trip {
    ($m:expr, $who:tt, $col:ident, $item:expr, $open:expr, $v:expr) => {{
        let r = round_trip!($m, $who, $col, $v);
        check("L741", &rng(&r.$col, $item, $open));
    }};
}

#[tokio::test]
async fn adapters__postgresql__range__test_create_tstzrange() {
    if rails_skipped() {
        return;
    }
    let m = setup().await;
    let r = round_trip!(m, new, tstz_range, span(tz(2010, 1, 1, 13, 30, 0), tz(2011, 2, 2, 19, 30, 0)));
    check("L263", &rng(&r.tstz_range, |v| v.ser(), Open::Time));
    check("L264", &rng(&r.tstz_range, |v| v.ser(), Open::Time));
}

#[tokio::test]
async fn adapters__postgresql__range__test_update_tstzrange() {
    if rails_skipped() {
        return;
    }
    let m = setup().await;
    equal_round_trip!(m, 101, tstz_range, |v| v.ser(), Open::Time,
        span(tz(2010, 1, 1, 19, 30, 0), tz(2011, 2, 2, 14, 30, 0)));
    nil_round_trip!(m, tstz_range, |v| v.ser(), Open::Time,
        span(tz(2010, 1, 1, 13, 30, 0), tz(2010, 1, 1, 13, 30, 0)));
}

#[tokio::test]
async fn adapters__postgresql__range__test_escaped_tstzrange() {
    if rails_skipped() {
        return;
    }
    let m = setup().await;
    equal_round_trip!(m, 101, tstz_range, |v| v.ser(), Open::Time,
        span(tz(-1000, 1, 1, 19, 30, 0), tz(2020, 2, 2, 14, 30, 0)));
}

/// An unbounded round trip: the reloaded record shows the assigned `exclude_end?`.
macro_rules! open_round_trip {
    ($m:expr, $col:ident, $flag:expr, $v:expr) => {{
        let first = find(&$m, 101).await;
        let saved = first.change().$col(Some($v)).update($m.db()).await;
        check("L751", &saved.is_ok());
        let r = saved
            .unwrap_or_else(|e| panic!("save: {e}"))
            .reload($m.db())
            .await
            .unwrap_or_else(|e| panic!("reload: {e}"));
        let (ts, tstz) = (
            if stringify!($col) == "ts_range" { Some($flag) } else { None },
            if stringify!($col) == "tstz_range" { Some($flag) } else { None },
        );
        check("L752", &rec_flags(&r, ts, tstz));
        check("L741", &rng_flag(&r.$col, |v| v.ser(), Open::Time, Some($flag)));
    }};
}

#[tokio::test]
async fn adapters__postgresql__range__test_unbounded_tstzrange() {
    if rails_skipped() {
        return;
    }
    let m = setup().await;
    let t = tz(2010, 1, 1, 19, 30, 0);
    open_round_trip!(m, tstz_range, true, PgRange::new(Bound::Included(t), Bound::Unbounded));
    open_round_trip!(m, tstz_range, false, PgRange::new(Bound::Unbounded, Bound::Included(t)));
}

#[tokio::test]
async fn adapters__postgresql__range__test_create_tsrange() {
    if rails_skipped() {
        return;
    }
    let m = setup().await;
    equal_round_trip!(m, new, ts_range, |v| v.ser(), Open::Time,
        span(ts(2010, 1, 1, 14, 30, 0), ts(2011, 2, 2, 14, 30, 0)));
}

#[tokio::test]
async fn adapters__postgresql__range__test_update_tsrange() {
    if rails_skipped() {
        return;
    }
    let m = setup().await;
    equal_round_trip!(m, 101, ts_range, |v| v.ser(), Open::Time,
        span(ts(2010, 1, 1, 14, 30, 0), ts(2011, 2, 2, 14, 30, 0)));
    nil_round_trip!(m, ts_range, |v| v.ser(), Open::Time,
        span(ts(2010, 1, 1, 14, 30, 0), ts(2010, 1, 1, 14, 30, 0)));
}

#[tokio::test]
async fn adapters__postgresql__range__test_escaped_tsrange() {
    if rails_skipped() {
        return;
    }
    let m = setup().await;
    equal_round_trip!(m, 101, ts_range, |v| v.ser(), Open::Time,
        span(ts(-1000, 1, 1, 14, 30, 0), ts(2020, 2, 2, 14, 30, 0)));
}

#[tokio::test]
async fn adapters__postgresql__range__test_unbounded_tsrange() {
    if rails_skipped() {
        return;
    }
    let m = setup().await;
    let t = ts(2010, 1, 1, 14, 30, 0);
    open_round_trip!(m, ts_range, false, PgRange::new(Bound::Included(t), Bound::Unbounded));
    open_round_trip!(m, ts_range, true, PgRange::new(Bound::Included(t), Bound::Unbounded));
    open_round_trip!(m, ts_range, false, PgRange::new(Bound::Unbounded, Bound::Included(t)));
    open_round_trip!(m, ts_range, true, PgRange::new(Bound::Unbounded, Bound::Excluded(t)));
}

#[tokio::test]
async fn adapters__postgresql__range__test_create_tstzrange_preserve_usec() {
    if rails_skipped() {
        return;
    }
    let m = setup().await;
    let r = round_trip!(m, new, tstz_range,
        span(tz(2010, 1, 1, 13, 30, 670_277), tz(2011, 2, 2, 19, 30, 745_125)));
    check("L405", &rng(&r.tstz_range, |v| v.ser(), Open::Time));
    check("L406", &rng(&r.tstz_range, |v| v.ser(), Open::Time));
}

#[tokio::test]
async fn adapters__postgresql__range__test_update_tstzrange_preserve_usec() {
    if rails_skipped() {
        return;
    }
    let m = setup().await;
    equal_round_trip!(m, 101, tstz_range, |v| v.ser(), Open::Time,
        span(tz(2010, 1, 1, 19, 30, 245_124), tz(2011, 2, 2, 14, 30, 451_274)));
    nil_round_trip!(m, tstz_range, |v| v.ser(), Open::Time,
        span(tz(2010, 1, 1, 13, 30, 245_124), tz(2010, 1, 1, 13, 30, 245_124)));
}

#[tokio::test]
async fn adapters__postgresql__range__test_create_tsrange_preserve_usec() {
    if rails_skipped() {
        return;
    }
    let m = setup().await;
    equal_round_trip!(m, new, ts_range, |v| v.ser(), Open::Time,
        span(ts(2010, 1, 1, 14, 30, 125_435), ts(2011, 2, 2, 14, 30, 225_435)));
}

#[tokio::test]
async fn adapters__postgresql__range__test_update_tsrange_preserve_usec() {
    if rails_skipped() {
        return;
    }
    let m = setup().await;
    equal_round_trip!(m, 101, ts_range, |v| v.ser(), Open::Time,
        span(ts(2010, 1, 1, 14, 30, 142_432), ts(2011, 2, 2, 14, 30, 224_242)));
    nil_round_trip!(m, ts_range, |v| v.ser(), Open::Time,
        span(ts(2010, 1, 1, 14, 30, 142_432), ts(2010, 1, 1, 14, 30, 142_432)));
}

fn dec(s: &str) -> Decimal {
    s.parse().unwrap_or_default()
}

fn day(y: i32, m: u32, d: u32) -> Date {
    Date::from_ymd_opt(y, m, d).unwrap_or_default()
}

#[tokio::test]
async fn adapters__postgresql__range__test_create_numrange() {
    if rails_skipped() {
        return;
    }
    let m = setup().await;
    equal_round_trip!(m, new, num_range, |v| v.ser(), Open::Decimal, span(dec("0.5"), dec("1")));
}

#[tokio::test]
async fn adapters__postgresql__range__test_update_numrange() {
    if rails_skipped() {
        return;
    }
    let m = setup().await;
    equal_round_trip!(m, 101, num_range, |v| v.ser(), Open::Decimal, span(dec("0.5"), dec("1")));
    nil_round_trip!(m, num_range, |v| v.ser(), Open::Decimal, span(dec("0.5"), dec("0.5")));
}

#[tokio::test]
async fn adapters__postgresql__range__test_create_daterange() {
    if rails_skipped() {
        return;
    }
    let m = setup().await;
    equal_round_trip!(m, new, date_range, |v| v.ser(), Open::Float, span(day(2012, 1, 1), day(2013, 1, 1)));
}

#[tokio::test]
async fn adapters__postgresql__range__test_update_daterange() {
    if rails_skipped() {
        return;
    }
    let m = setup().await;
    equal_round_trip!(m, 101, date_range, |v| v.ser(), Open::Float, span(day(2012, 2, 3), day(2012, 2, 10)));
    nil_round_trip!(m, date_range, |v| v.ser(), Open::Float, span(day(2012, 2, 3), day(2012, 2, 3)));
}

#[tokio::test]
async fn adapters__postgresql__range__test_create_int4range() {
    if rails_skipped() {
        return;
    }
    let m = setup().await;
    equal_round_trip!(m, new, int4_range, |v| v.ser(), Open::Float, span(3, 50));
}

#[tokio::test]
async fn adapters__postgresql__range__test_update_int4range() {
    if rails_skipped() {
        return;
    }
    let m = setup().await;
    equal_round_trip!(m, 101, int4_range, |v| v.ser(), Open::Float, span(6, 10));
    nil_round_trip!(m, int4_range, |v| v.ser(), Open::Float, span(3, 3));
}

#[tokio::test]
async fn adapters__postgresql__range__test_create_int8range() {
    if rails_skipped() {
        return;
    }
    let m = setup().await;
    equal_round_trip!(m, new, int8_range, |v| v.ser(), Open::Float, span(30, 50));
}

#[tokio::test]
async fn adapters__postgresql__range__test_update_int8range() {
    if rails_skipped() {
        return;
    }
    let m = setup().await;
    equal_round_trip!(m, 101, int8_range, |v| v.ser(), Open::Float, span(60000, 10_000_000));
    nil_round_trip!(m, int8_range, |v| v.ser(), Open::Float, span(39999, 39999));
}

// ---- where, update_all, text bounds, endless ---------------------------------------------

fn between(lo: i32, hi: i32) -> PgRange<i32> {
    PgRange::new(Bound::Included(lo), Bound::Included(hi))
}

#[tokio::test]
async fn adapters__postgresql__range__test_where_by_attribute_with_range() {
    if rails_skipped() {
        return;
    }
    let m = setup().await;
    let record = PostgresqlRange::new()
        .int4_range(Some(between(1, 100)))
        .create(m.db())
        .await
        .unwrap_or_else(|e| panic!("create!: {e}"));
    let found = PostgresqlRange::query()
        .filter(PostgresqlRange::int4_range.eq(between(1, 100)))
        .first(m.db())
        .await
        .unwrap_or_else(|e| panic!("take: {e}"));
    check("L508", &found.map(|r| rec(&r)));
    let _ = record;
}

#[tokio::test]
async fn adapters__postgresql__range__test_where_by_attribute_with_range_in_array() {
    if rails_skipped() {
        return;
    }
    let m = setup().await;
    PostgresqlRange::new()
        .int4_range(Some(between(1, 100)))
        .create(m.db())
        .await
        .unwrap_or_else(|e| panic!("create!: {e}"));
    let found = PostgresqlRange::query()
        .filter(PostgresqlRange::int4_range.in_list([between(1, 100)]))
        .first(m.db())
        .await
        .unwrap_or_else(|e| panic!("take: {e}"));
    check("L514", &found.map(|r| rec(&r)));
}

#[tokio::test]
async fn adapters__postgresql__range__test_update_all_with_ranges() {
    if rails_skipped() {
        return;
    }
    let m = setup().await;
    PostgresqlRange::query()
        .filter(PostgresqlRange::id.gt(105_i64))
        .delete_all(m.db())
        .await
        .ok();
    PostgresqlRange::new()
        .create(m.db())
        .await
        .unwrap_or_else(|e| panic!("create!: {e}"));
    for _ in 0..2 {
        PostgresqlRange::query()
            .all_rows()
            .change()
            .int8_range(Some(PgRange::new(Bound::Included(1_i64), Bound::Included(100))))
            .update_all(m.db())
            .await
            .unwrap_or_else(|e| panic!("update_all: {e}"));
    }
    let first = PostgresqlRange::query()
        .order_by(PostgresqlRange::id)
        .first(m.db())
        .await
        .unwrap_or_else(|e| panic!("first: {e}"));
    check(
        "L522",
        &first.map_or(Value::Null, |r| rng(&r.int8_range, |v| v.ser(), Open::Float)),
    );
}

/// `@connection.execute("INSERT INTO postgresql_ranges (id, string_range) VALUES (<id>, '<text>')")`
/// and `PostgresqlRange.find(id).string_range`.
async fn string_range_of(m: &Mig, id: i64, value_sql: &str) -> Value {
    sql(
        m,
        &format!("INSERT INTO postgresql_ranges (id, string_range) VALUES ({id}, {value_sql})"),
    )
    .await;
    rng(&find(m, id).await.string_range, |v| v.0.ser(), Open::Nil)
}

#[tokio::test]
async fn adapters__postgresql__range__test_ranges_correctly_unescape_output() {
    if rails_skipped() {
        return;
    }
    let m = setup().await;
    check("L541", &string_range_of(&m, 106, r#"'["ca""t","do\\g")'"#).await);
}

#[tokio::test]
async fn adapters__postgresql__range__test_ranges_correctly_parse_quoted_bounds_with_commas() {
    if rails_skipped() {
        return;
    }
    let m = setup().await;
    check("L551", &string_range_of(&m, 107, r#"'["a,b","c,d")'"#).await);
}

#[tokio::test]
async fn adapters__postgresql__range__test_ranges_parse_quoted_bounds_with_commas_quotes_and_backslashes(
) {
    if rails_skipped() {
        return;
    }
    let m = setup().await;
    check("L562", &string_range_of(&m, 108, r#"'["a,""b","c\\,d")'"#).await);
}

#[tokio::test]
async fn adapters__postgresql__range__test_ranges_parse_partially_quoted_bounds_with_commas() {
    if rails_skipped() {
        return;
    }
    let m = setup().await;
    check("L573", &string_range_of(&m, 109, r#"'["x,y",z)'"#).await);
}

#[tokio::test]
async fn adapters__postgresql__range__test_ranges_parse_open_bounds_with_commas() {
    if rails_skipped() {
        return;
    }
    let m = setup().await;
    check("L582", &string_range_of(&m, 110, r#"'["a,b",)'"#).await);
    check("L589", &string_range_of(&m, 111, r#"'[,"c,d")'"#).await);
}

#[tokio::test]
async fn adapters__postgresql__range__test_ranges_parse_bounds_containing_newlines() {
    if rails_skipped() {
        return;
    }
    let m = setup().await;
    check(
        "L600",
        &string_range_of(
            &m,
            112,
            "stringrange('a' || chr(10) || 'b', 'c' || chr(10) || 'd', '[)')",
        )
        .await,
    );
}

#[tokio::test]
async fn adapters__postgresql__range__test_ranges_parse_empty_string_bounds() {
    if rails_skipped() {
        return;
    }
    let m = setup().await;
    check("L611", &string_range_of(&m, 113, r#"'["","z")'"#).await);
}

#[tokio::test]
async fn adapters__postgresql__range__test_endless_range_values() {
    if rails_skipped() {
        return;
    }
    let m = setup().await;
    let created = PostgresqlRange::new()
        .int4_range(Some(PgRange::new(Bound::Included(1), Bound::Unbounded)))
        .int8_range(Some(PgRange::new(Bound::Included(10_i64), Bound::Unbounded)))
        .float_range(Some(PgRange::new(Bound::Included(CustomRange(0.5)), Bound::Unbounded)))
        .create(m.db())
        .await
        .unwrap_or_else(|e| panic!("create!: {e}"));
    let r = find(&m, created.id).await;
    check("L635", &rng(&r.int4_range, |v| v.ser(), Open::Float));
    check("L636", &rng(&r.int8_range, |v| v.ser(), Open::Float));
    check("L637", &rng(&r.float_range, |v| v.0.ser(), Open::Float));
}

// ---- type_cast_for_schema -----------------------------------------------------------------
//
// Rails' `type_cast_for_schema(range)` is a Ruby literal. loco-orm's is `PgRange::schema_literal`,
// the Rust expression the schema dumper writes for a range default, so each port states the
// Ruby text for that Rust literal. Only the shape is translated (bounds, `..` against `...`,
// infinities); nothing about the values is decided here.

fn ruby_bound(text: &str) -> Option<String> {
    let t = text.trim();
    if let Some(rest) = t.strip_prefix("loco_orm::pg::Infinitable::") {
        return match rest {
            "NegInfinity" => Some("-::Float::INFINITY".to_owned()),
            "Infinity" => Some("::Float::INFINITY".to_owned()),
            _ => ruby_bound(rest.strip_prefix("Finite(")?.strip_suffix(')')?),
        };
    }
    if let Some(n) = t
        .strip_suffix("_i32")
        .or_else(|| t.strip_suffix("_i64"))
        .filter(|n| n.parse::<i64>().is_ok())
    {
        return Some(n.to_owned());
    }
    if let Some(args) = t.strip_prefix("loco_orm::Decimal::new(").and_then(|r| r.strip_suffix(')')) {
        let (mantissa, scale) = args.split_once(", ")?;
        let d = Decimal::new(mantissa.strip_suffix("_i64")?.parse().ok()?, scale.parse().ok()?);
        return Some(d.to_string());
    }
    let date = |s: &str| -> Option<(i32, u32, u32)> {
        let args = s.strip_prefix("loco_orm::Date::from_ymd_opt(")?;
        let mut parts = args.split(')').next()?.split(", ");
        Some((parts.next()?.parse().ok()?, parts.next()?.parse().ok()?, parts.next()?.parse().ok()?))
    };
    if t.starts_with("loco_orm::Date::from_ymd_opt(") && t.ends_with(".expect(\"date\")") {
        let (y, m, d) = date(t)?;
        return Some(format!("\"{y:04}-{m:02}-{d:02}\""));
    }
    if t.contains("and_hms_micro_opt(") {
        let (y, m, d) = date(t)?;
        let hms = t.split("and_hms_micro_opt(").nth(1)?.split(')').next()?;
        let mut p = hms.split(", ");
        let (h, mi, s) = (p.next()?, p.next()?, p.next()?);
        return Some(format!(
            "\"{y:04}-{m:02}-{d:02} {:02}:{:02}:{:02}\"",
            h.parse::<u32>().ok()?,
            mi.parse::<u32>().ok()?,
            s.parse::<u32>().ok()?
        ));
    }
    None
}

/// The Ruby `type_cast_for_schema` text for a `schema_literal`.
fn ruby_literal(literal: &str) -> String {
    let body = literal
        .split_once("::from(")
        .and_then(|(_, r)| r.strip_suffix(')'));
    let Some(body) = body else {
        return format!("unsupported: {literal}");
    };
    // The top-level `..=` / `..`, outside any parentheses.
    let mut depth = 0_i32;
    let bytes = body.as_bytes();
    let mut at = None;
    for (i, c) in body.char_indices() {
        match c {
            '(' => depth += 1,
            ')' => depth -= 1,
            '.' if depth == 0 && bytes.get(i + 1) == Some(&b'.') && at.is_none() => at = Some(i),
            _ => {}
        }
    }
    let Some(i) = at else {
        return format!("unsupported: {literal}");
    };
    let (lo, rest) = body.split_at(i);
    let (op, hi) = rest
        .strip_prefix("..=")
        .map(|h| ("..", h))
        .or_else(|| rest.strip_prefix("..").map(|h| ("...", h)))
        .unwrap_or(("...", ""));
    let side = |s: &str| {
        if s.is_empty() {
            Some("nil".to_owned())
        } else {
            ruby_bound(s)
        }
    };
    match (side(lo), side(hi)) {
        (Some(a), Some(b)) => format!("{a}{op}{b}"),
        _ => format!("unsupported: {literal}"),
    }
}

fn schema_text<T: loco_orm::pg::RangeBound>(range: &PgRange<T>) -> String {
    ruby_literal(&range.schema_literal().unwrap_or_default())
}

/// `type_cast_for_schema` is not reached through a record: a `Cx` still opens the test.
async fn open() -> Mig {
    Mig::new().await
}

#[tokio::test]
async fn adapters__postgresql__range__test_type_cast_for_schema_with_integer_subtype() {
    if rails_skipped() {
        return;
    }
    let _m = open().await;
    check("L658", &schema_text(&span(1, 10)));
    check("L659", &schema_text(&between(1, 10)));
}

#[tokio::test]
async fn adapters__postgresql__range__test_type_cast_for_schema_with_date_subtype() {
    if rails_skipped() {
        return;
    }
    let _m = open().await;
    check("L666", &schema_text(&span(day(2024, 1, 1), day(2025, 1, 1))));
}

#[tokio::test]
async fn adapters__postgresql__range__test_type_cast_for_schema_with_timestamp_subtype() {
    if rails_skipped() {
        return;
    }
    let _m = open().await;
    check(
        "L674",
        &schema_text(&span(ts(2024, 1, 1, 0, 0, 0), ts(2025, 1, 1, 0, 0, 0))),
    );
}

#[tokio::test]
async fn adapters__postgresql__range__test_type_cast_for_schema_with_infinity() {
    if rails_skipped() {
        return;
    }
    let _m = open().await;
    let range = PgRange::new(
        Bound::Included(loco_orm::pg::Infinitable::<Decimal>::NegInfinity),
        Bound::Included(loco_orm::pg::Infinitable::<Decimal>::Infinity),
    );
    check("L682", &schema_text(&range));
}

#[tokio::test]
async fn adapters__postgresql__range__test_type_cast_for_schema_with_infinity_date_range() {
    if rails_skipped() {
        return;
    }
    use loco_orm::pg::Infinitable::{Finite, Infinity, NegInfinity};
    let _m = open().await;
    check(
        "L699",
        &schema_text(&PgRange::new(Bound::Included(NegInfinity), Bound::Excluded(Finite(day(2025, 1, 1))))),
    );
    check(
        "L701",
        &schema_text(&PgRange::new(Bound::Included(Finite(day(2024, 1, 1))), Bound::Excluded(Infinity))),
    );
}
