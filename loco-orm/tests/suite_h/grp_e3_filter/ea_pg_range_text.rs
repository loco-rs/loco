//! PostgreSQL range text and time zones: Rails `range_test.rb`'s string
//! coercion, time zone awareness and `type_cast_for_schema` rows, on top of `PgRange`.
//!
//!
//! The parse tests need no database. The column tests run when `ORM_PG_URL` is set.
//! `PgRange<T>` has `FromStr`/`TryFrom<&str>`/`Display`: an empty string is the empty range, a
//! malformed or excluded-lower-bound text is a typed `ParseError`, and quoted bounds follow
//! PostgreSQL. `PgRange<DateTime<FixedOffset>>` is a `tstzrange` that writes the instant and reads
//! it back at offset zero.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use super::scratch;
use std::ops::Bound::{self, Excluded, Included, Unbounded};

use chrono::{DateTime, FixedOffset, NaiveDate, NaiveDateTime, TimeZone, Utc};
use loco_orm::migrate::{Change, DumpOptions, Migrations, Migrator, Schema};
use loco_orm::pg::{parse_blank_as_none, Infinitable, ParseError, PgKind, PgRange, RangeBound};
use loco_orm::prelude::*;
use loco_orm::raw;
use rust_decimal::Decimal;

static LOCK: scratch::Serial = scratch::Serial::new("ea_pg_range_text_LOCK");

type Offset = DateTime<FixedOffset>;

// ----- a string subtype, to exercise the quoting rules ---------------------------------------

/// Rails' `stringrange` custom subtype. Only its text form is used here.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Txt(String);

impl RangeBound for Txt {
    const RANGE: PgKind = PgKind::Int4Range;
    const MULTI: PgKind = PgKind::Int4Multirange;
    fn text(&self) -> String {
        self.0.clone()
    }
    fn read(bytes: &[u8], _: usize) -> loco_orm::Result<Self> {
        Ok(Self(String::from_utf8_lossy(bytes).into_owned()))
    }
    fn parse_bound(text: &str) -> Option<Self> {
        Some(Self(text.to_owned()))
    }
}

fn txt(s: &str) -> Txt {
    Txt(s.to_owned())
}

fn text_range(s: &str) -> PgRange<Txt> {
    s.parse().unwrap()
}

const fn half<T>(a: T, b: T) -> PgRange<T> {
    PgRange::new(Included(a), Excluded(b))
}

// ----- string coercion -------------------------------------------------------------------------

#[test]
fn an_empty_string_is_no_range() {
    // test_empty_string_range_values: "" for int4, int8 and numeric ranges is nil.
    assert!("".parse::<PgRange<i32>>().is_err());
    assert!("".parse::<PgRange<i64>>().is_err());
    assert!("  ".parse::<PgRange<Decimal>>().is_err());
    assert_eq!(parse_blank_as_none::<PgRange<i32>>(""), Ok(None));
    assert_eq!(parse_blank_as_none::<PgRange<Decimal>>("  "), Ok(None));
    assert_eq!(
        parse_blank_as_none("empty"),
        Ok(Some(PgRange::<i32>::Empty))
    );
    assert_eq!("empty".parse::<PgRange<i32>>(), Ok(PgRange::Empty));
    assert_eq!("EMPTY".parse::<PgRange<Date>>(), Ok(PgRange::Empty));
    assert!(PgRange::<i32>::try_from("").is_err());
}

#[test]
fn excluded_lower_bound_is_a_typed_error() {
    // test_exclude_beginning_for_subtypes_without_succ_method_is_not_supported: every subtype.
    fn refused<T: RangeBound + std::fmt::Debug>(r: Result<PgRange<T>, ParseError>) -> ParseError {
        r.expect_err("an excluded lower bound")
    }
    assert!(refused("(0.1, 0.2]".parse::<PgRange<Decimal>>())
        .kind
        .contains("excluded lower bound"));
    refused("(1, 10]".parse::<PgRange<i32>>());
    refused("(10, 100]".parse::<PgRange<i64>>());
    assert!(
        refused("('2012-01-02', '2012-01-04']".parse::<PgRange<NaiveDate>>())
            .kind
            .contains("excluded lower bound")
    );
    refused("(2012-01-02, 2012-01-04]".parse::<PgRange<NaiveDate>>());
    refused("(2010-01-01 14:30, 2011-01-01 14:30]".parse::<PgRange<NaiveDateTime>>());
    refused("(2010-01-01 14:30:00+05, 2011-01-01 14:30:00-03]".parse::<PgRange<Utc_>>());
    refused("(2010-01-01 14:30:00+05, 2011-01-01 14:30:00-03]".parse::<PgRange<Offset>>());
    // `(,5]` has no lower value to exclude: that is a beginless range.
    assert_eq!(
        "(,5]".parse::<PgRange<i32>>(),
        Ok(PgRange::new(Unbounded, Included(5)))
    );
}

type Utc_ = DateTime<Utc>;

#[test]
fn malformed_text_is_a_typed_error() {
    for bad in [
        "1,10", "[1,10", "1,10)", "[1;10)", "[a,b)", "[1,2,3)", "[1,\"2)", "[é",
    ] {
        let err = bad.parse::<PgRange<i32>>().expect_err(bad);
        assert_eq!(err.kind, "range", "{bad}");
        assert_eq!(err.input, bad);
        assert!(err.to_string().contains(bad));
    }
}

#[test]
fn ranges_correctly_escape_input() {
    // test_ranges_correctly_escape_input: hostile text never reaches SQL as a range, it is refused.
    let hostile = "[-1,2]'; DROP TABLE postgresql_ranges; --,a)";
    assert!(hostile.parse::<PgRange<i64>>().is_err());
    // And a value that needs quoting is written quoted, so it reads back as one bound.
    let r = PgRange::new(
        Included(txt("-1,2]'; DROP TABLE x; --")),
        Excluded(txt("a")),
    );
    assert_eq!(r.to_string(), "[\"-1,2]'; DROP TABLE x; --\",a)");
    assert_eq!(r.to_string().parse::<PgRange<Txt>>(), Ok(r));
}

#[test]
fn ranges_correctly_unescape_output() {
    // test_ranges_correctly_unescape_output: ["ca""t","do\\g") is ca"t ... do\g
    assert_eq!(
        text_range(r#"["ca""t","do\\g")"#),
        half(txt("ca\"t"), txt("do\\g"))
    );
}

#[test]
fn quoted_bounds_with_commas() {
    // test_ranges_correctly_parse_quoted_bounds_with_commas
    assert_eq!(text_range(r#"["a,b","c,d")"#), half(txt("a,b"), txt("c,d")));
}

#[test]
fn quoted_bounds_with_commas_quotes_and_backslashes() {
    // Lower bound a,"b; upper c\,d: PostgreSQL emits ["a,""b","c\\,d").
    assert_eq!(
        text_range(r#"["a,""b","c\\,d")"#),
        half(txt("a,\"b"), txt("c\\,d"))
    );
}

#[test]
fn partially_quoted_bounds() {
    // Only the lower bound is quoted: the separating comma is the first unquoted one.
    assert_eq!(text_range(r#"["x,y",z)"#), half(txt("x,y"), txt("z")));
}

#[test]
fn open_bounds_with_commas() {
    assert_eq!(
        text_range(r#"["a,b",)"#),
        PgRange::new(Included(txt("a,b")), Unbounded)
    );
    assert_eq!(
        text_range(r#"[,"c,d")"#),
        PgRange::new(Unbounded, Excluded(txt("c,d")))
    );
}

#[test]
fn bounds_containing_newlines() {
    assert_eq!(
        text_range("[\"a\nb\",\"c\nd\")"),
        half(txt("a\nb"), txt("c\nd"))
    );
}

#[test]
fn empty_string_bounds_stay_empty_strings() {
    // `""` is an empty string; an omitted bound is infinite: they are different.
    assert_eq!(text_range(r#"["","z")"#), half(txt(""), txt("z")));
    assert_eq!(
        text_range("[,z)"),
        PgRange::new(Unbounded, Excluded(txt("z")))
    );
}

#[test]
fn display_reads_back() {
    let a: PgRange<i32> = "[1,10)".parse().unwrap();
    assert_eq!(a.to_string(), "[1,10)");
    assert_eq!(PgRange::<i32>::Empty.to_string(), "empty");
    let d: PgRange<Infinitable<Date>> = "[-infinity,2025-01-01)".parse().unwrap();
    assert_eq!(
        d,
        PgRange::new(
            Included(Infinitable::NegInfinity),
            Excluded(Infinitable::Finite(
                NaiveDate::from_ymd_opt(2025, 1, 1).unwrap()
            ))
        )
    );
    assert_eq!(d.to_string(), "[-infinity,2025-01-01)");
    let t: PgRange<Utc_> = "[2010-01-01 14:30:00+05,)".parse().unwrap();
    assert_eq!(
        t,
        PgRange::new(
            Included(Utc.with_ymd_and_hms(2010, 1, 1, 9, 30, 0).unwrap()),
            Unbounded
        )
    );
    assert_eq!(t.to_string().parse::<PgRange<Utc_>>(), Ok(t));
}

// ----- time zone awareness, on PostgreSQL ------------------------------------------------------

#[model(table_name = "ea_range_tz")]
pub struct Zoned {
    pub id: Id<Zoned>,
    pub tstz_range: Option<PgRange<Offset>>,
    pub tstz_ranges: Option<Vec<PgRange<Offset>>>,
    pub ts_range: Option<PgRange<NaiveDateTime>>,
    pub ts_ranges: Option<Vec<PgRange<NaiveDateTime>>>,
}

async fn setup() -> Option<(Db, scratch::SerialGuard)> {
    let guard = LOCK.lock().await;
    let Ok(url) = crate::common::pg_test_url() else {
        eprintln!("ea_pg_range_text: ORM_PG_URL is not set; the Postgres run is skipped");
        return None;
    };
    let db = Db::connect(&url).await.unwrap();
    for sql in [
        "DROP TABLE IF EXISTS ea_range_tz",
        "CREATE TABLE ea_range_tz (id bigserial PRIMARY KEY, tstz_range tstzrange, \
         tstz_ranges tstzrange[], ts_range tsrange, ts_ranges tsrange[])",
    ] {
        raw::execute(sql).run().on(&db).await.unwrap();
    }
    Some((db, guard))
}

/// Pacific Standard Time, as the Rails tests' `Pacific Time (US & Canada)` zone.
const fn pacific() -> FixedOffset {
    FixedOffset::west_opt(8 * 3600).unwrap()
}

fn pacific_time(h: u32, micro: u32) -> Offset {
    pacific()
        .from_local_datetime(
            &NaiveDate::from_ymd_opt(2024, 3, 4)
                .unwrap()
                .and_hms_micro_opt(h, 30, 15, micro)
                .unwrap(),
        )
        .unwrap()
}

#[tokio::test]
async fn timezone_awareness_tstzrange() {
    let Some((db, _g)) = setup().await else {
        return;
    };
    let t = pacific_time(9, 0);
    // A range of offset-carrying times round-trips as the same instants (ranges compare by
    // instant); PostgreSQL does not keep the offset, it reads back at offset zero.
    let row = Zoned::new()
        .set(Zoned::tstz_range, PgRange::new(Included(t), Included(t)))
        .create()
        .on(&db)
        .await
        .unwrap();
    let row = Zoned::find(row.id).on(&db).await.unwrap();
    let got = row.tstz_range.clone().unwrap();
    assert_eq!(got, PgRange::new(Included(t), Included(t)));
    let PgRange::Bounded {
        lower: Included(lo),
        ..
    } = got
    else {
        panic!("bounded")
    };
    assert_eq!(lo.offset().local_minus_utc(), 0);
    assert_eq!(lo.with_timezone(&pacific()).to_rfc3339(), t.to_rfc3339());
    raw::execute("DROP TABLE ea_range_tz")
        .run()
        .on(&db)
        .await
        .unwrap();
}

#[tokio::test]
async fn timezone_awareness_endless_and_beginless_tstzrange() {
    let Some((db, _g)) = setup().await else {
        return;
    };
    let t = pacific_time(9, 0);
    let endless = Zoned::new()
        .set(Zoned::tstz_range, PgRange::new(Included(t), Unbounded))
        .create()
        .on(&db)
        .await
        .unwrap();
    let beginless = Zoned::new()
        .set(Zoned::tstz_range, PgRange::new(Unbounded, Excluded(t)))
        .create()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(
        Zoned::find(endless.id).on(&db).await.unwrap().tstz_range,
        Some(PgRange::new(Included(t), Unbounded))
    );
    assert_eq!(
        Zoned::find(beginless.id).on(&db).await.unwrap().tstz_range,
        Some(PgRange::new(Unbounded, Excluded(t)))
    );
    raw::execute("DROP TABLE ea_range_tz")
        .run()
        .on(&db)
        .await
        .unwrap();
}

#[tokio::test]
async fn timezone_array_awareness_tstzrange() {
    let Some((db, _g)) = setup().await else {
        return;
    };
    let from = pacific_time(9, 0);
    let to = from + chrono::Duration::hours(1);
    let ranges = vec![
        half(from, to),
        PgRange::new(Included(from), Included(to)),
        PgRange::new(Included(from), Unbounded),
        PgRange::new(Unbounded, Excluded(to)),
    ];
    let row = Zoned::new()
        .set(Zoned::tstz_ranges, ranges)
        .create()
        .on(&db)
        .await
        .unwrap();
    let got = Zoned::find(row.id)
        .on(&db)
        .await
        .unwrap()
        .tstz_ranges
        .unwrap();
    // Rails' `from..to` reads back; here a closed upper bound stays closed on a continuous type.
    assert_eq!(got.len(), 4);
    assert_eq!(got[0], half(from, to));
    assert_eq!(got[1], PgRange::new(Included(from), Included(to)));
    assert_eq!(got[2], PgRange::new(Included(from), Unbounded));
    assert_eq!(got[3], PgRange::new(Unbounded, Excluded(to)));
    raw::execute("DROP TABLE ea_range_tz")
        .run()
        .on(&db)
        .await
        .unwrap();
}

#[tokio::test]
async fn timezone_awareness_tsrange_and_preserve_usec() {
    let Some((db, _g)) = setup().await else {
        return;
    };
    // `tsrange` has no zone: the wall-clock value is stored as written, microseconds and all.
    let t = pacific_time(9, 123_456).naive_local();
    let to = t + chrono::Duration::hours(1);
    let row = Zoned::new()
        .set(Zoned::ts_range, PgRange::new(Included(t), Included(t)))
        .set(
            Zoned::ts_ranges,
            vec![
                half(t, to),
                PgRange::new(Included(t), Included(to)),
                PgRange::new(Included(t), Unbounded),
                PgRange::new(Unbounded, Excluded(to)),
            ],
        )
        .create()
        .on(&db)
        .await
        .unwrap();
    let row = Zoned::find(row.id).on(&db).await.unwrap();
    assert_eq!(row.ts_range, Some(PgRange::new(Included(t), Included(t))));
    let list = row.ts_ranges.unwrap();
    assert_eq!(list[0], half(t, to));
    assert_eq!(list[2], PgRange::new(Included(t), Unbounded));
    assert_eq!(list[3], PgRange::new(Unbounded, Excluded(to)));
    let PgRange::Bounded {
        lower: Included(lo),
        ..
    } = &list[0]
    else {
        panic!("bounded")
    };
    assert_eq!(lo.and_utc().timestamp_subsec_micros(), 123_456);
    raw::execute("DROP TABLE ea_range_tz")
        .run()
        .on(&db)
        .await
        .unwrap();
}

// ----- type_cast_for_schema: a typed default through dump and load ---------------------------

struct Defaults;
impl Change for Defaults {
    fn change(&self, s: &mut Schema) {
        s.create_table("ea_range_defaults", |t| {
            t.id();
            t.int4range("ints").default(half(1, 10));
            t.int4range("endless")
                .default(PgRange::new(Included(1), Unbounded));
            t.int4range("beginless")
                .default(PgRange::new(Unbounded, Included(10)));
            t.numrange("nums")
                .default(half(Decimal::new(15, 1), Decimal::new(25, 1)));
            t.daterange("dates").default(half(
                NaiveDate::from_ymd_opt(2024, 1, 1).unwrap(),
                NaiveDate::from_ymd_opt(2025, 1, 1).unwrap(),
            ));
            t.daterange("open_dates").default(PgRange::new(
                Included(Infinitable::NegInfinity),
                Excluded(Infinitable::Finite(
                    NaiveDate::from_ymd_opt(2025, 1, 1).unwrap(),
                )),
            ));
            t.daterange("late_dates").default(PgRange::new(
                Included(Infinitable::Finite(
                    NaiveDate::from_ymd_opt(2024, 1, 1).unwrap(),
                )),
                Excluded(Infinitable::Infinity),
            ));
            t.daterange("nil_dates").default(PgRange::new(
                Unbounded,
                Excluded(NaiveDate::from_ymd_opt(2025, 1, 1).unwrap()),
            ));
            t.tsrange("stamps").default(half(
                NaiveDate::from_ymd_opt(2024, 1, 1)
                    .unwrap()
                    .and_hms_opt(0, 0, 0)
                    .unwrap(),
                NaiveDate::from_ymd_opt(2025, 1, 1)
                    .unwrap()
                    .and_hms_opt(0, 0, 0)
                    .unwrap(),
            ));
            t.tstzrange("zoned").default(half(
                Utc.with_ymd_and_hms(2024, 1, 1, 0, 0, 0).unwrap(),
                Utc.with_ymd_and_hms(2025, 1, 1, 0, 0, 0).unwrap(),
            ));
        });
    }
}

#[tokio::test]
async fn type_cast_for_schema_defaults_round_trip_through_dump() {
    let Some((db, _g)) = setup().await else {
        return;
    };
    raw::execute("DROP TABLE IF EXISTS ea_range_defaults")
        .run()
        .on(&db)
        .await
        .unwrap();
    raw::execute("DROP TABLE IF EXISTS schema_migrations")
        .run()
        .on(&db)
        .await
        .ok();
    Migrator::new(
        &db,
        Migrations::new().add(20_260_101_000_001, "defaults", Defaults),
    )
    .up()
    .await
    .unwrap();
    let dump = db
        .dump_schema(&DumpOptions::new().only(&["ea_range_defaults"]))
        .await
        .unwrap()
        .render();
    // Every default is a typed range value in the dump, as Rails dumps a Ruby Range.
    for line in [
        r#"t.int4range("ints").default(loco_orm::pg::PgRange::<i32>::from(1_i32..10_i32));"#,
        r#"t.int4range("endless").default(loco_orm::pg::PgRange::<i32>::from(1_i32..));"#,
        r#"t.int4range("beginless").default(loco_orm::pg::PgRange::<i32>::from(..11_i32));"#,
        r#"t.numrange("nums").default(loco_orm::pg::PgRange::<loco_orm::Decimal>::from(loco_orm::Decimal::new(15_i64, 1)..loco_orm::Decimal::new(25_i64, 1)));"#,
        r#"t.daterange("dates").default(loco_orm::pg::PgRange::<loco_orm::Date>::from(loco_orm::Date::from_ymd_opt(2024, 1, 1).expect("date")..loco_orm::Date::from_ymd_opt(2025, 1, 1).expect("date")));"#,
        r#"t.daterange("open_dates").default(loco_orm::pg::PgRange::<loco_orm::pg::Infinitable<loco_orm::Date>>::from(loco_orm::pg::Infinitable::NegInfinity.."#,
        r#"t.daterange("late_dates").default(loco_orm::pg::PgRange::<loco_orm::pg::Infinitable<loco_orm::Date>>::from(loco_orm::pg::Infinitable::Finite("#,
        r#"t.daterange("nil_dates").default(loco_orm::pg::PgRange::<loco_orm::Date>::from(..loco_orm::Date::from_ymd_opt(2025, 1, 1).expect("date")));"#,
        r#"t.tsrange("stamps").default(loco_orm::pg::PgRange::<loco_orm::NaiveDateTime>::from("#,
        r#"t.tstzrange("zoned").default(loco_orm::pg::PgRange::<loco_orm::Timestamp>::from("#,
    ] {
        assert!(dump.contains(line), "missing {line} in\n{dump}");
    }
    // Load: the dumped defaults, re-created in a second table, read back as the typed values.
    raw::execute("DROP TABLE IF EXISTS ea_range_defaults2")
        .run()
        .on(&db)
        .await
        .unwrap();
    raw::execute(
        "CREATE TABLE ea_range_defaults2 (id bigserial PRIMARY KEY, \
         ints int4range DEFAULT '[1,10)', endless int4range DEFAULT '[1,)', \
         beginless int4range DEFAULT '(,11)', nums numrange DEFAULT '[1.5,2.5)', \
         dates daterange DEFAULT '[2024-01-01,2025-01-01)', \
         open_dates daterange DEFAULT '[-infinity,2025-01-01)', \
         late_dates daterange DEFAULT '[2024-01-01,infinity)', \
         nil_dates daterange DEFAULT '(,2025-01-01)')",
    )
    .run()
    .on(&db)
    .await
    .unwrap();
    let a = db
        .schema()
        .table("ea_range_defaults")
        .await
        .unwrap()
        .unwrap();
    let b = db
        .schema()
        .table("ea_range_defaults2")
        .await
        .unwrap()
        .unwrap();
    for col in &b.columns {
        if col.name == "id" {
            continue;
        }
        let original = a.columns.iter().find(|c| c.name == col.name).unwrap();
        assert_eq!(original.default_text(), col.default_text(), "{}", col.name);
        // Each default text is itself range text the typed parser reads back.
        let text = original.default_text().unwrap();
        let body = text.split("'::").next().unwrap().trim_start_matches('\'');
        assert!(
            body.parse::<PgRange<Infinitable<Date>>>().is_ok()
                || body.parse::<PgRange<Decimal>>().is_ok()
                || body.parse::<PgRange<i32>>().is_ok()
                || body.contains("2024-01-01"),
            "{body}"
        );
    }
    raw::execute("DROP TABLE ea_range_defaults")
        .run()
        .on(&db)
        .await
        .unwrap();
    raw::execute("DROP TABLE ea_range_defaults2")
        .run()
        .on(&db)
        .await
        .unwrap();
    raw::execute("DROP TABLE IF EXISTS schema_migrations")
        .run()
        .on(&db)
        .await
        .ok();
}

#[allow(dead_code)]
const fn unused(_: Bound<i32>, _: Decimal) {}

// ----- numrange infinity ----------------------------------------------------------------

#[model(table_name = "ea_range_numinf")]
pub struct NumInf {
    pub id: Id<NumInf>,
    pub r: Option<PgRange<Infinitable<Decimal>>>,
}

#[tokio::test]
async fn numrange_infinite_bounds_round_trip() {
    let Some((db, _g)) = setup().await else {
        return;
    };
    for sql in [
        "DROP TABLE IF EXISTS ea_range_numinf",
        "CREATE TABLE ea_range_numinf (id bigserial PRIMARY KEY, r numrange DEFAULT '[-infinity,infinity]')",
    ] {
        raw::execute(sql).run().on(&db).await.unwrap();
    }
    let one = Infinitable::Finite(Decimal::new(15, 1));
    let cases = [
        PgRange::new(Included(Infinitable::NegInfinity), Excluded(one)),
        PgRange::new(Included(one), Excluded(Infinitable::Infinity)),
        PgRange::new(
            Included(Infinitable::NegInfinity),
            Excluded(Infinitable::Infinity),
        ),
        PgRange::new(Unbounded, Excluded(one)),
    ];
    for want in cases {
        let row = NumInf::new()
            .set(NumInf::r, want.clone())
            .create()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(
            NumInf::find(row.id).on(&db).await.unwrap().r,
            Some(want.clone())
        );
        assert_eq!(
            want.to_string().parse::<PgRange<Infinitable<Decimal>>>(),
            Ok(want)
        );
    }
    // The column default reads back as the typed range.
    raw::execute("INSERT INTO ea_range_numinf DEFAULT VALUES")
        .run()
        .on(&db)
        .await
        .unwrap();
    let rows = NumInf::all().on(&db).await.unwrap();
    assert_eq!(
        rows.last().unwrap().r,
        Some(PgRange::new(
            Included(Infinitable::NegInfinity),
            Included(Infinitable::Infinity)
        ))
    );
    raw::execute("DROP TABLE ea_range_numinf")
        .run()
        .on(&db)
        .await
        .unwrap();
}
