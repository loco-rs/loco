//! The PostgreSQL value types in JSON.
use super::*;
use loco_orm::pg::{
    BitString, Box2D, Cidr, Circle, Citext, Hstore, HstoreArray, Inet, Infinitable, IntervalArray,
    IntervalText, LSeg, Line, Ltree, MacAddr, Money, Oid, Path, PgInterval, PgMultirange,
    PgNumeric, PgRange, Point, Polygon, TsQuery, Tsvector, Xml,
};
use loco_orm::NaiveDateTime;
use serde::{de::DeserializeOwned, Serialize};
use serde_json::{json, Value};

/// `value` is written as `form`, and `form` read as `value`.
fn is<T: Serialize + DeserializeOwned + PartialEq + std::fmt::Debug>(value: T, form: Value) {
    assert_eq!(serde_json::to_value(&value).unwrap(), form);
    assert_eq!(serde_json::from_value::<T>(form.clone()).unwrap(), value);
    let yaml = serde_yaml::to_string(&value).unwrap();
    assert_eq!(serde_yaml::from_str::<T>(&yaml).unwrap(), value, "{yaml}");
}

#[test]
fn a_value_is_the_text_postgresql_has_for_it() {
    is(Point::new(1.0, 2.5), json!({"x": 1.0, "y": 2.5}));
    is("{1,2,3}".parse::<Line>().unwrap(), json!("{1,2,3}"));
    is(
        "[(0,0),(1,1)]".parse::<LSeg>().unwrap(),
        json!("[(0,0),(1,1)]"),
    );
    is(
        "(1,1),(0,0)".parse::<Box2D>().unwrap(),
        json!("(1,1),(0,0)"),
    );
    is(
        "[(0,0),(1,1)]".parse::<Path>().unwrap(),
        json!("[(0,0),(1,1)]"),
    );
    is(
        "((0,0),(1,1))".parse::<Polygon>().unwrap(),
        json!("((0,0),(1,1))"),
    );
    is("<(1,2),3>".parse::<Circle>().unwrap(), json!("<(1,2),3>"));
    is("10.0.0.1/8".parse::<Inet>().unwrap(), json!("10.0.0.1/8"));
    is("10.0.0.0/8".parse::<Cidr>().unwrap(), json!("10.0.0.0/8"));
    is(
        "08:00:2b:01:02:03".parse::<MacAddr>().unwrap(),
        json!("08:00:2b:01:02:03"),
    );
    is(BitString::parse("0101").unwrap(), json!("0101"));
    is(Ltree::parse("a.b").unwrap(), json!("a.b"));
    is(Money("-1.50".parse().unwrap()), json!("-1.50"));
    is(Oid(u32::MAX), json!(u32::MAX));
    is(
        PgNumeric::from("7.50".parse::<Decimal>().unwrap()),
        json!("7.50"),
    );
    is(PgNumeric::NaN, json!("NaN"));
    is(PgNumeric::NegInfinity, json!("-Infinity"));
    is(Xml::new("<a/>"), json!("<a/>"));
    is(Citext::new("Ann"), json!("Ann"));
    is(Tsvector::new("'a' 'b'"), json!("'a' 'b'"));
    is(TsQuery::new("a & b"), json!("a & b"));
    is(
        HstoreArray(vec![
            Some(Hstore::new().with("a", "1").with_null("b")),
            None,
        ]),
        json!([{"a": "1", "b": null}, null]),
    );
    is(PgRange::from(1..5), json!("[1,5)"));
    is(PgRange::<i64>::Empty, json!("empty"));
    is(PgRange::from(..7_i32), json!("(,7)"));
    let days = ["2024-01-02", "2024-02-01"].map(|day| day.parse::<Date>().unwrap());
    is(
        PgRange::from(days[0]..days[1]),
        json!("[2024-01-02,2024-02-01)"),
    );
    is(
        PgMultirange::from_iter([1..3, 5..7]),
        json!("{[1,3),[5,7)}"),
    );
    is(Infinitable::Finite(days[0]), json!("2024-01-02"));
    is(Infinitable::<Date>::NegInfinity, json!("-infinity"));
    let moment = "2024-01-02T03:04:05.000006Z";
    is(
        Infinitable::Finite(moment.parse::<Timestamp>().unwrap()),
        json!(moment),
    );
}

/// Any part may be negative, and none is lost.
#[test]
fn an_interval_is_an_iso_8601_duration() {
    is(PgInterval::default(), json!("PT0S"));
    is(PgInterval::new(14, 3, 5_500_000), json!("P1Y2M3DT5.5S"));
    is(PgInterval::new(-14, 3, -1), json!("P-1Y-2M3DT-0.000001S"));
    is(PgInterval::hours(24), json!("PT24H"));
    is(PgInterval::days(1), json!("P1D"));
    // More than a float holds.
    is(
        PgInterval::new(0, 0, 9_007_199_254_740_993),
        json!("PT2501999H47M34.740993S"),
    );
    for end in [
        PgInterval::new(i32::MIN, i32::MIN, i64::MIN),
        PgInterval::new(i32::MAX, i32::MAX, i64::MAX),
    ] {
        is(end, json!(end.iso8601()));
    }
    is(
        IntervalArray(vec![Some(PgInterval::days(1)), None]),
        json!(["P1D", null]),
    );
    is(vec![PgInterval::months(1)], json!(["P1M"]));
    is(IntervalText::new("1 day"), json!("1 day"));

    let read = |text: &str| serde_json::from_value::<PgInterval>(json!(text));
    for (text, micros) in [
        ("PT1.5H", 5_400_000_000),
        ("PT0.0000005S", 1),
        ("PT-0.0000005S", -1),
        ("PT0.0000004999999999999999999999999S", 0),
        ("PT.5S", 500_000),
        ("PT5.S", 5_000_000),
    ] {
        assert_eq!(read(text).unwrap(), PgInterval::new(0, 0, micros), "{text}");
    }
    assert_eq!(read("P2W").unwrap(), PgInterval::days(14));
}

#[test]
fn a_text_that_is_no_value_is_refused() {
    fn refused<T: DeserializeOwned + std::fmt::Debug>(texts: &[&str]) {
        let kind = std::any::type_name::<T>();
        let odd = [
            "", " ", "-", "é", "\0", "(", "[", "{", "<", "\"", ",", "(,", "{\"", "[\\",
        ];
        for text in odd.iter().chain(texts) {
            let read = serde_json::from_value::<T>(json!(text));
            assert!(read.is_err(), "{kind} took {text:?}: {read:?}");
        }
        for other in [json!(null), json!(true), json!({"b": 1})] {
            assert!(serde_json::from_value::<T>(other).is_err(), "{kind}");
        }
    }
    refused::<PgInterval>(&[
        "1 day",
        "P",
        "PT",
        "P1",
        "P1DT",
        "P1H",
        "PT1D",
        "P1.5D",
        "P--1D",
        "PT1.2.3S",
        "PT.S",
        "PT-S",
        "PT1é",
        "P2147483648D",
        "P178956971Y",
        "P2147483647D1D",
        "P306783379W",
        "PT9223372036855S",
        "PT99999999999999999999999999999999999999999H",
        "PT2562047788HT",
        "PT2562047788H1M",
        "PT9223372036854.775808S",
    ]);
    refused::<Inet>(&["10.0.0.256", "10.0.0.1/33"]);
    refused::<Cidr>(&["10.0.0"]);
    refused::<MacAddr>(&["08:00:2b"]);
    refused::<PgNumeric>(&["1x"]);
    refused::<Circle>(&["<(1,2)>"]);
    refused::<PgRange<i32>>(&["1...5", "[a,b)"]);
    refused::<PgMultirange<i32>>(&["{[1,3)", "[1,3)"]);
    refused::<Infinitable<Date>>(&["never", "2024-02-30"]);
    refused::<Infinitable<NaiveDateTime>>(&["2024-01-02"]);
}
