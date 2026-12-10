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
    let Some(PgRange::Bounded { lower, upper }) = r else {
        return Value::Null;
    };
    let bound = |b: &Bound<T>| match b {
        Bound::Included(v) | Bound::Excluded(v) => Some(item(v)),
        Bound::Unbounded => None,
    };
    let (lo, hi) = (bound(lower), bound(upper));
    let exclusive = !matches!(upper, Bound::Included(_));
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
    json!({ "__record": "PostgresqlRange", "attributes": {
        "id": r.id,
        "date_range": rng(&r.date_range, |v| v.ser(), Open::Float),
        "num_range": rng(&r.num_range, |v| v.ser(), Open::Decimal),
        "ts_range": rng(&r.ts_range, |v| v.ser(), Open::Time),
        "ts_ranges": r.ts_ranges.as_ref().map_or(Value::Null, |a| Value::Array(
            a.iter().map(|x| rng(&Some(x.clone()), |v| v.ser(), Open::Time)).collect())),
        "tstz_range": rng(&r.tstz_range, |v| v.ser(), Open::Time),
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
