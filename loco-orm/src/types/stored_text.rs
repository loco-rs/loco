//! Values read from the text a database keeps for them: a column's literal default. PostgreSQL prints a year before 1
//! with `BC` and one past 9999 with all its digits, and an old offset with its seconds (`-04:56:02`).

use chrono::{Duration, NaiveDateTime, NaiveTime, Timelike};

use super::{cast, Date, Timestamp};
use crate::exec::DefaultTimezone;

/// `2004-01-01`, `12004-01-01`, `0044-03-15 BC`.
pub(crate) fn date(text: &str) -> Option<Date> {
    let (day, bc) = era(text);
    day_of(day, bc)
}

fn era(text: &str) -> (&str, bool) {
    let text = text.trim();
    text.strip_suffix(" BC")
        .map_or((text, false), |t| (t.trim_end(), true))
}

fn day_of(text: &str, bc: bool) -> Option<Date> {
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    let mut parts = text.split('-');
    let (year, month, day) = (parts.next()?, parts.next()?, parts.next()?);
    if parts.next().is_some() || year.len() < 4 || ![year, month, day].into_iter().all(digits) {
        return None;
    }
    let year: i32 = year.parse().ok()?;
    let year = if bc { 1 - year } else { year };
    Date::from_ymd_opt(year, month.parse().ok()?, day.parse().ok()?)
}

/// A date, a clock, and the seconds east of UTC the text names, if it does.
pub(crate) fn stamp(text: &str) -> Option<(NaiveDateTime, Option<i64>)> {
    let (text, bc) = era(text);
    let (day, rest) = text.split_once([' ', 'T'])?;
    let (clock, zone) = rest.split_at(rest.find(['Z', '+', '-']).unwrap_or(rest.len()));
    let clock = NaiveTime::parse_from_str(clock.trim_end(), "%H:%M:%S%.f").ok()?;
    let clock = clock.with_nanosecond(clock.nanosecond() / 1000 * 1000)?;
    let offset = match zone {
        "" => None,
        "Z" => Some(0),
        zone => {
            let sign = if zone.starts_with('-') { -1 } else { 1 };
            let mut seconds = 0;
            let mut parts = zone[1..].split(':');
            for unit in [3600, 60, 1] {
                let Some(part) = parts.next() else { break };
                if part.len() != 2 || !part.bytes().all(|b| b.is_ascii_digit()) {
                    return None;
                }
                seconds += part.parse::<i64>().ok()? * unit;
            }
            if parts.next().is_some() {
                return None;
            }
            Some(sign * seconds)
        }
    };
    Some((day_of(day, bc)?.and_time(clock), offset))
}

/// The instant a text names: at its own offset, else as a wall time in `zone`.
pub(crate) fn instant(text: &str, zone: DefaultTimezone) -> Option<Timestamp> {
    let (stamp, offset) = stamp(text).or_else(|| {
        let (moment, named) = cast::datetime_and_offset(text)?;
        Some((moment.naive_utc(), named.then_some(0)))
    })?;
    match offset {
        Some(seconds) => stamp
            .checked_sub_signed(Duration::seconds(seconds))
            .map(|t| t.and_utc()),
        None => Some(crate::multiparameter::instant(stamp, zone)),
    }
}

/// An element of an array's text: its text (`None` for `NULL`), or an array of the next dimension.
#[derive(Debug, PartialEq)]
pub(crate) enum Item {
    Leaf(Option<String>),
    List(Vec<Self>),
}

/// PostgreSQL array text (`{1,NULL,"a b"}`, `{{1,2},{3,4}}`) with its dimensions kept. `None` for any other text.
pub(crate) fn array(text: &str, delimiter: char) -> Option<Vec<Item>> {
    let text = text.trim();
    // The bounds a text may start with (`[0:1]={1,2}`) are dropped.
    let text = if text.starts_with('[') {
        text.split_once('=')?.1
    } else {
        text
    };
    let mut chars = text.strip_prefix('{')?.chars();
    let mut open: Vec<Vec<Item>> = vec![Vec::new()];
    // The element being read, and whether a part of it was quoted.
    let mut leaf: Option<(String, bool)> = None;
    while let Some(c) = chars.next() {
        match c {
            '{' if leaf.is_none() => open.push(Vec::new()),
            '}' => {
                let mut list = open.pop()?;
                list.extend(leaf.take().map(finished));
                match open.last_mut() {
                    Some(outer) => outer.push(Item::List(list)),
                    None => return chars.as_str().is_empty().then_some(list),
                }
            }
            '"' => {
                let (cur, quoted) = leaf.get_or_insert_default();
                *quoted = true;
                loop {
                    match chars.next()? {
                        '\\' => cur.push(chars.next()?),
                        '"' => break,
                        c => cur.push(c),
                    }
                }
            }
            c if c == delimiter => {
                let list = open.last_mut()?;
                list.extend(leaf.take().map(finished));
            }
            c if c.is_whitespace() && leaf.is_none() => {}
            '\\' => leaf.get_or_insert_default().0.push(chars.next()?),
            c => leaf.get_or_insert_default().0.push(c),
        }
    }
    None
}

fn finished((text, quoted): (String, bool)) -> Item {
    Item::Leaf(if quoted {
        Some(text)
    } else {
        let text = text.trim_end();
        (!text.eq_ignore_ascii_case("null")).then(|| text.to_owned())
    })
}

/// The elements of a one-dimensional array's text.
pub(crate) fn list(text: &str, delimiter: char) -> Option<Vec<Option<String>>> {
    array(text, delimiter)?
        .into_iter()
        .map(|item| match item {
            Item::Leaf(text) => Some(text),
            Item::List(_) => None,
        })
        .collect()
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "test code")]
mod tests {
    use super::*;

    fn at(text: &str) -> Option<Timestamp> {
        instant(text, DefaultTimezone::Utc)
    }

    #[test]
    fn dates_and_instants_as_postgresql_prints_them() {
        assert_eq!(date("0044-03-15 BC"), Date::from_ymd_opt(-43, 3, 15));
        assert_eq!(date("12004-01-01"), Date::from_ymd_opt(12004, 1, 1));
        assert_eq!(date("2004-02-30"), None);
        assert_eq!(date("now"), None);
        let old = at("1800-01-01 00:00:00-04:56:02").unwrap();
        assert_eq!(old, "1800-01-01T04:56:02Z".parse::<Timestamp>().unwrap());
        assert_eq!(
            at("0044-03-15 01:00:00+01 BC").map(|t| t.naive_utc()),
            Date::from_ymd_opt(-43, 3, 15).and_then(|d| d.and_hms_opt(0, 0, 0))
        );
        // The other forms Rails casts.
        assert_eq!(at("Jan 1 2004 10:00"), at("2004-01-01T10:00:00Z"));
        assert_eq!(at("2004-01-01"), at("2004-01-01 00:00:00"));
        assert_eq!(at("infinity"), None);
    }

    #[test]
    fn arrays_keep_their_dimensions() {
        let leaf = |t: &str| Item::Leaf(Some(t.to_owned()));
        assert_eq!(
            array("{{1,2},{3,NULL}}", ','),
            Some(vec![
                Item::List(vec![leaf("1"), leaf("2")]),
                Item::List(vec![leaf("3"), Item::Leaf(None)]),
            ])
        );
        assert_eq!(
            array(r#"[0:3]={a b,"","null","x,\"y\\"}"#, ','),
            Some(vec![leaf("a b"), leaf(""), leaf("null"), leaf(r#"x,"y\"#)])
        );
        assert_eq!(array("{}", ','), Some(vec![]));
        assert_eq!(array("{1,2", ','), None);
        assert_eq!(array("{1}2", ','), None);
        assert_eq!(array("1,2", ','), None);
        assert_eq!(list("{(1,2);(3,4)}", ';').map(|l| l.len()), Some(2));
        assert_eq!(list("{{1}}", ','), None);
    }
}
