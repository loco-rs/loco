//! Values written as Rails writes them: the time of an instant, and headers of an encrypted message.
use loco_orm::crypto::{Header, JsonSerializer, Message};
use loco_orm::exec::DefaultTimezone;
use loco_orm::msgpack::MessagePackSerializer;
use loco_orm::prelude::*;
use loco_orm::raw::quoting::quoted_time;
use loco_orm::Dialect;

use super::support::alone;

/// `test_quoted_time_dst_local`: the zone is asked about 1 January, whatever the date.
#[test]
fn the_time_of_an_instant_is_quoted_on_one_day() {
    if !alone("TZ", "America/New_York") {
        return;
    }
    let july = chrono::DateTime::parse_from_rfc3339("2000-07-01T00:00:00+04:30").unwrap();
    assert_eq!(quoted_time(&july, DefaultTimezone::Local), "14:30:00");
    assert_eq!(quoted_time(&july, DefaultTimezone::Utc), "19:30:00");
}

/// `Properties` takes a float and `nil` as well.
#[test]
fn a_header_holds_a_float_or_nothing() {
    let mut message = Message::new(Some(b"x".to_vec()));
    let headers = [
        ("f", Header::from(123.5)),
        ("w", Header::from(2.0)),
        ("n", Header::Null),
        ("i", Header::from(2)),
    ];
    for (name, header) in headers.clone() {
        message.add_header(name, header).unwrap();
    }
    let text = JsonSerializer::dump(&message);
    assert!(
        text.contains(r#""h":{"f":123.5,"w":2.0,"n":null,"i":2}"#),
        "{text}"
    );
    let read = [
        JsonSerializer::load(&text).unwrap(),
        MessagePackSerializer::load(&MessagePackSerializer::dump(&message)).unwrap(),
    ];
    for read in read {
        assert_eq!(read, message);
        for (name, header) in &headers {
            assert_eq!(read.headers.get(name), Some(header));
        }
    }
}

/// Rails `sanitize_sql_array(["?", true])`: `TRUE` on SQLite too, where a column's boolean is `1`; a decimal is its plain
/// number and a time has no fraction of zero.
#[test]
fn a_sanitized_value_is_quoted_as_rails_quotes_it() {
    use loco_orm::{raw::condition, Dialect};
    let at = |micros: u32| chrono::DateTime::from_timestamp(1_700_000_000, micros * 1_000).unwrap();
    for d in [Dialect::Sqlite, Dialect::Postgres] {
        let zone = if d == Dialect::Postgres { "+00" } else { "" };
        for (cond, want) in [
            (condition("a = ?").bind(true), "a = TRUE".to_owned()),
            (condition("a = ?").bind(false), "a = FALSE".to_owned()),
            (
                condition("a IN (?)").bind_list([true, false]),
                "a IN (TRUE,FALSE)".to_owned(),
            ),
            (
                condition("a = :a").bind_named("a", false),
                "a = FALSE".to_owned(),
            ),
            (
                condition("?").bind(loco_orm::Decimal::new(-1250, 2)),
                "-12.5".to_owned(),
            ),
            (
                condition("?").bind(at(0)),
                "'2023-11-14 22:13:20'".to_owned(),
            ),
            (
                condition("?").bind(at(1)),
                format!("'2023-11-14 22:13:20.000001{zone}'"),
            ),
        ] {
            assert_eq!(cond.sanitized(d).unwrap(), want, "{d:?}");
        }
    }
}

/// `to_sql` writes a value as `quote` does on both databases, not as `SQLite` is sent it.
#[test]
fn to_sql_writes_a_boolean_and_a_decimal_as_rails_does() {
    let price = "1.50".parse::<loco_orm::Decimal>().unwrap();
    let query = super::Shop::filter(
        loco_orm::raw::condition("a = ? AND b = ?")
            .bind(true)
            .bind(price),
    );
    for dialect in [Dialect::Sqlite, Dialect::Postgres] {
        let text = query.to_sql_inline(dialect).unwrap();
        assert!(text.ends_with("WHERE (a = TRUE AND b = 1.50)"), "{text}");
    }
}
