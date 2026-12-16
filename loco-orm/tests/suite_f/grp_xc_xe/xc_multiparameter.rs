//! Multiparameter attribute assignment (D2214): Rails `AttributeAssignment#assign_multiparameter_attributes`.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]
use chrono::{Datelike, Timelike};
use loco_orm::multiparameter::Tz;
use loco_orm::multiparameter::{self, Zone};
use loco_orm::DefaultTimezone;

const UTC: Zone = Zone::Default(DefaultTimezone::Utc);

#[test]
fn a_date_needs_year_month_and_day() {
    let full = [("d(1i)", "2004"), ("d(2i)", "6"), ("d(3i)", "24")];
    let date = multiparameter::assign_date("d", full)
        .expect("assign")
        .expect("a date");
    assert_eq!((date.year(), date.month(), date.day()), (2004, 6, 24));
    for blank in [
        [("d(1i)", ""), ("d(2i)", "6"), ("d(3i)", "24")],
        [("d(1i)", "2004"), ("d(2i)", ""), ("d(3i)", "24")],
        [("d(1i)", "2004"), ("d(2i)", "6"), ("d(3i)", "")],
        [("d(1i)", ""), ("d(2i)", ""), ("d(3i)", "")],
    ] {
        assert_eq!(
            multiparameter::assign_date("d", blank).expect("assign"),
            None
        );
    }
}

#[test]
fn a_datetime_defaults_hour_and_minute_and_rejects_a_missing_date() {
    let pairs = [
        ("t(1i)", "2004"),
        ("t(2i)", "12"),
        ("t(3i)", "12"),
        ("t(5i)", "12"),
        ("t(6i)", "02"),
    ];
    let t = multiparameter::assign_datetime("t", pairs, UTC)
        .expect("assign")
        .expect("a time")
        .wall();
    assert_eq!((t.hour(), t.minute(), t.second()), (0, 12, 2));

    let err = multiparameter::assign_datetime("t", [("t(4i)", "16"), ("t(5i)", "24")], UTC)
        .expect_err("no date");
    assert_eq!(err.0[0].attribute, "t");
    assert!(err
        .to_string()
        .starts_with("1 error(s) on assignment of multiparameter attributes"));
}

#[test]
fn a_part_out_of_range_is_an_error() {
    let pairs = [
        ("t(1i)", "2004"),
        ("t(2i)", "6"),
        ("t(3i)", "24"),
        ("t(4i)", "2004"),
        ("t(5i)", "36"),
        ("t(6i)", "64"),
    ];
    assert!(multiparameter::assign_datetime("t", pairs, UTC).is_err());
}

#[test]
fn an_aware_attribute_is_read_in_its_zone() {
    let pacific = Tz::America__Los_Angeles;
    let pairs = [
        ("t(1i)", "2004"),
        ("t(2i)", "6"),
        ("t(3i)", "24"),
        ("t(4i)", "16"),
        ("t(5i)", "24"),
    ];
    let t = multiparameter::assign_datetime("t", pairs, Zone::Aware(pacific))
        .expect("assign")
        .expect("a time");
    assert_eq!(t.instant().hour(), 23);
    assert_eq!(t.instant().day(), 24);
    assert_eq!(t.wall().hour(), 16);
    assert_eq!(t.time_zone(), Some(pacific));
}

#[test]
fn a_composed_attribute_takes_its_values_in_position_order() {
    let out_of_order = [("a(3)", "c"), ("a(2)", "b"), ("a(1)", "a")];
    let values = multiparameter::assign_composed("a", out_of_order, 3)
        .expect("assign")
        .expect("values");
    assert_eq!(
        values,
        [
            Some("a".to_owned()),
            Some("b".to_owned()),
            Some("c".to_owned())
        ]
    );

    assert!(multiparameter::assign_composed("a", [("a(2)", "b"), ("a(3)", "c")], 3).is_err());
    assert!(multiparameter::assign_composed(
        "a",
        [("a(1)", "a"), ("a(2)", "b"), ("a(3000)", "c")],
        3
    )
    .is_err());
}

#[test]
fn an_assembled_value_did_not_come_from_the_user() {
    let cast = loco_orm::types::cast::Casted::assembled("2004-06-24", Some(1));
    assert!(!cast.came_from_user());
}
