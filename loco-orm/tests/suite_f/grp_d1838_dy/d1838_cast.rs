//! D1838: `loco_orm::cast`, Rails' assignment casting from text. The values are what
//! `Item.new(attr: text).attr` holds in Rails 8.1.4.1 (the corpus app `typecast` compares the full
//! list with `ActiveRecord` on both dialects).
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::cast::{self, Casted};

#[test]
fn integer_is_ruby_to_i() {
    assert_eq!(cast::integer("12abc"), Some(12));
    assert_eq!(cast::integer(" 12 "), Some(12));
    assert_eq!(cast::integer("1e3"), Some(1));
    assert_eq!(cast::integer("1_000"), Some(1000));
    assert_eq!(cast::integer("abc"), Some(0));
    assert_eq!(cast::integer(""), None);
    assert_eq!(cast::integer("  "), None);
    assert_eq!(cast::integer_for_write("abc", 4).unwrap(), Some(0));
    assert!(cast::integer_for_write("2147483648", 4).is_err());
    assert_eq!(cast::integer_serialize("abc", 4).unwrap(), None);
}

#[test]
fn boolean_false_values_only() {
    for f in ["0", "f", "F", "false", "FALSE", "off", "OFF"] {
        assert_eq!(cast::boolean(f), Some(false), "{f}");
    }
    for t in ["no", "n", "1", "t", " ", "False", "on"] {
        assert_eq!(cast::boolean(t), Some(true), "{t}");
    }
    assert_eq!(cast::boolean(""), None);
}

#[test]
fn dates_and_times_that_do_not_exist_are_nil() {
    assert!(cast::date("2020-13-45").is_none());
    assert!(cast::date("2023-02-29").is_none());
    assert_eq!(cast::date("2020-1-2").unwrap().to_string(), "2020-01-02");
    assert_eq!(
        cast::date("2020-01-02 10:00").unwrap().to_string(),
        "2020-01-02"
    );
    // Ruby's Time.utc rolls a day past the month's end over
    assert_eq!(
        cast::datetime("2020-02-30 10:00:00").unwrap().to_rfc3339(),
        "2020-03-01T10:00:00+00:00"
    );
    assert!(cast::datetime("2020-13-01 00:00:00").is_none());
    assert_eq!(
        cast::datetime("2020-01-02 03:04:05+02:00")
            .unwrap()
            .to_rfc3339(),
        "2020-01-02T01:04:05+00:00"
    );
}

#[test]
fn casted_keeps_the_text() {
    let c = Casted::from_user("12abc", cast::integer);
    assert_eq!(
        (c.before_type_cast(), c.came_from_user(), c.value()),
        ("12abc", true, &Some(12))
    );
    let d = Casted::from_database("12", Some(12_i64));
    assert!(!d.came_from_user());
}
