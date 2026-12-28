//! `adapters/postgresql/range_test.rb` time-zone-aware ranges (D2929): `self.time_zone_aware_types += [:tsrange, :tstzrange]`
//! makes the bounds of a `tsrange` / `tstzrange` (and of an array of them) `TimeWithZone` in `Time.zone`. The attribute
//! types are `loco_orm::zone::{ZonedTstzRangeAttr, ZonedTsRangeAttr, ZonedTstzRangesAttr, ZonedTsRangesAttr}`; an assigned
//! range of strings is read with `TimeZone::parse_range`, as Rails casts it.
use chrono::{TimeZone as _, Timelike, Utc};
use loco_orm::pg::PgRange;
use loco_orm::types::Attr;
use loco_orm::zone::{
    with_zone, TimeWithZone, TimeZone, ZonedRange, ZonedTsRangeAttr, ZonedTsRangesAttr,
    ZonedTstzRangeAttr, ZonedTstzRangesAttr,
};
use loco_orm_conformance::mig::Mig;
use loco_orm_conformance::oracle::{check_held, check_pair_equal, rails_skipped};
use loco_orm_conformance::prelude::*;
use serde_json::{json, Value};
use std::ops::Bound;

const TZ: &str = "Pacific Time (US & Canada)";

#[model(table_name = "postgresql_range_zones")]
pub struct ZoneRange {
    pub id: Id<ZoneRange>,
    pub ts_range: Option<Attr<ZonedTsRangeAttr>>,
    pub tstz_range: Option<Attr<ZonedTstzRangeAttr>>,
    pub ts_ranges: Option<Attr<ZonedTsRangesAttr>>,
    pub tstz_ranges: Option<Attr<ZonedTstzRangesAttr>>,
}

async fn table() -> Mig {
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table("postgresql_range_zones", |t| {
            t.id();
            t.tsrange("ts_range").null();
            t.tstzrange("tstz_range").null();
            t.array("ts_ranges", |e| {
                e.tsrange();
            })
            .null();
            t.array("tstz_ranges", |e| {
                e.tstzrange();
            })
            .null();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("setup: {e}"));
    m
}

/// `Time.current` of the recording, as the zone shows it.
fn current(zone: TimeZone, at: (u32, u32, u32)) -> TimeWithZone {
    zone.show(
        Utc.with_ymd_and_hms(2026, 12, 10, at.0, at.1, at.2)
            .unwrap(),
    )
}

/// `time.to_s`: `2026-12-10 13:16:13 -0800`.
fn to_s(t: &TimeWithZone) -> String {
    format!(
        "{} {:+03}00",
        t.time().format("%Y-%m-%d %H:%M:%S"),
        t.offset_hours()
    )
}

fn time_json(t: &TimeWithZone) -> Value {
    json!(t
        .time()
        .and_utc()
        .checked_sub_signed(chrono::Duration::hours(i64::from(t.offset_hours())))
        .unwrap()
        .format("%Y-%m-%dT%H:%M:%S%.6fZ")
        .to_string())
}

/// A Ruby `Range` of times: `[begin, end, exclude_end]`.
fn rng(r: &ZonedRange, exclude_end: bool) -> Value {
    let end = |b: &Bound<TimeWithZone>| match b {
        Bound::Included(t) | Bound::Excluded(t) => time_json(t),
        Bound::Unbounded => Value::Null,
    };
    match r {
        PgRange::Bounded { lower, upper } => {
            json!({"__range": [end(lower), end(upper), exclude_end]})
        }
        PgRange::Empty => Value::Null,
    }
}

/// `assert_equal expected, actual` of two ranges: the Ruby literal when they are the same range, the actual one otherwise.
#[allow(
    clippy::ref_option,
    reason = "the helper is called with `&row.column` at every call site; `Option<&T>` would need `.as_ref()` at each"
)]
fn same(expected: &ZonedRange, actual: &Option<ZonedRange>, exclude_end: bool) -> Value {
    match actual {
        Some(a) if a == expected => rng(expected, exclude_end),
        Some(a) => rng(a, !exclude_end),
        None => Value::Null,
    }
}

/// `assert_equal ActiveSupport::TimeZone[tz], bound.time_zone`. Rails records the zone as an object, which `check`
/// skips, so the comparison is made here.
#[track_caller]
fn zone_is(key: &str, got: Option<TimeZone>, zone: TimeZone) {
    check_held(key, &["assert_equal"], got == Some(zone));
}

#[allow(
    clippy::ref_option,
    reason = "the helper is called with `&row.column` at every call site; `Option<&T>` would need `.as_ref()` at each"
)]
const fn zone_of(r: &Option<ZonedRange>, end: bool) -> Option<TimeZone> {
    match r {
        Some(PgRange::Bounded { lower, upper }) => match if end { upper } else { lower } {
            Bound::Included(t) | Bound::Excluded(t) => Some(t.time_zone()),
            Bound::Unbounded => None,
        },
        _ => None,
    }
}

#[derive(Clone, Copy)]
enum Col {
    Ts,
    Tstz,
}

/// Save a record holding `v` in the column and read it back (`record.save!; record.reload`).
async fn round(m: &Mig, col: Col, v: ZonedRange) -> ZonedRange {
    let saved = match col {
        Col::Ts => {
            ZoneRange::new()
                .set(ZoneRange::ts_range, Attr(v))
                .create()
                .on(m.db())
                .await
        }
        Col::Tstz => {
            ZoneRange::new()
                .set(ZoneRange::tstz_range, Attr(v))
                .create()
                .on(m.db())
                .await
        }
    }
    .unwrap();
    let back = ZoneRange::find(saved.id).on(m.db()).await.unwrap();
    match col {
        Col::Ts => back.ts_range.unwrap().0,
        Col::Tstz => back.tstz_range.unwrap().0,
    }
}

async fn round_all(m: &Mig, col: Col, v: Vec<ZonedRange>) -> Vec<ZonedRange> {
    let saved = match col {
        Col::Ts => {
            ZoneRange::new()
                .set(ZoneRange::ts_ranges, Attr(v))
                .create()
                .on(m.db())
                .await
        }
        Col::Tstz => {
            ZoneRange::new()
                .set(ZoneRange::tstz_ranges, Attr(v))
                .create()
                .on(m.db())
                .await
        }
    }
    .unwrap();
    let back = ZoneRange::find(saved.id).on(m.db()).await.unwrap();
    match col {
        Col::Ts => back.ts_ranges.unwrap().0,
        Col::Tstz => back.tstz_ranges.unwrap().0,
    }
}

/// One `time_zone_aware` range test: the range is assigned as strings, compared, saved, reloaded and compared again; the
/// bound that is checked for its zone is the end (`end_zone`) or the begin.
#[allow(
    clippy::fn_params_excessive_bools,
    reason = "mirrors the Rails test helper signature"
)]
async fn single(
    col: Col,
    at: (u32, u32, u32),
    lower: bool,
    upper: bool,
    exclude_end: bool,
    end_zone: bool,
    keys: [&str; 4],
) {
    let m = table().await;
    let zone = TimeZone::named(TZ).unwrap();
    with_zone(zone, async {
        let time = current(zone, at);
        let s = to_s(&time);
        let parsed = zone.parse(&s).unwrap();
        let expected = PgRange::new(
            if lower {
                Bound::Included(parsed)
            } else {
                Bound::Unbounded
            },
            match (upper, exclude_end) {
                (false, _) => Bound::Unbounded,
                (true, true) => Bound::Excluded(parsed),
                (true, false) => Bound::Included(parsed),
            },
        );
        let assigned = zone.parse_range(
            lower.then_some(s.as_str()),
            upper.then_some(s.as_str()),
            exclude_end,
        );
        // The new record's attribute, before the save.
        let new = ZoneRange::new();
        let held = match col {
            Col::Ts => new
                .set(ZoneRange::ts_range, Attr(assigned.clone()))
                .attribute(ZoneRange::ts_range)
                .map(|a| a.0),
            Col::Tstz => new
                .set(ZoneRange::tstz_range, Attr(assigned.clone()))
                .attribute(ZoneRange::tstz_range)
                .map(|a| a.0),
        };
        check(keys[0], &same(&expected, &held, exclude_end));
        zone_is(keys[1], zone_of(&held, end_zone), zone);
        let read = round(&m, col, assigned).await;
        check(keys[2], &same(&expected, &Some(read.clone()), exclude_end));
        zone_is(keys[3], zone_of(&Some(read), end_zone), zone);
    })
    .await;
}

#[tokio::test]
async fn adapters__postgresql__range__test_timezone_awareness_tzrange() {
    if rails_skipped() {
        return;
    }
    single(
        Col::Tstz,
        (21, 16, 11),
        true,
        true,
        false,
        false,
        ["L180", "L181", "L186", "L187"],
    )
    .await;
}

#[tokio::test]
async fn adapters__postgresql__range__test_timezone_awareness_endless_tzrange() {
    if rails_skipped() {
        return;
    }
    single(
        Col::Tstz,
        (21, 16, 10),
        true,
        false,
        false,
        false,
        ["L200", "L201", "L206", "L207"],
    )
    .await;
}

#[tokio::test]
async fn adapters__postgresql__range__test_timezone_awareness_beginless_tzrange() {
    if rails_skipped() {
        return;
    }
    single(
        Col::Tstz,
        (21, 16, 12),
        false,
        true,
        false,
        true,
        ["L220", "L221", "L226", "L227"],
    )
    .await;
}

#[tokio::test]
async fn adapters__postgresql__range__test_timezone_awareness_tsrange() {
    if rails_skipped() {
        return;
    }
    single(
        Col::Ts,
        (21, 16, 12),
        true,
        true,
        false,
        false,
        ["L322", "L323", "L328", "L329"],
    )
    .await;
}

#[tokio::test]
async fn adapters__postgresql__range__test_timezone_awareness_endless_tsrange() {
    if rails_skipped() {
        return;
    }
    single(
        Col::Ts,
        (21, 16, 12),
        true,
        false,
        true,
        false,
        ["L342", "L343", "L348", "L349"],
    )
    .await;
}

#[tokio::test]
async fn adapters__postgresql__range__test_timezone_awareness_beginless_tsrange() {
    if rails_skipped() {
        return;
    }
    single(
        Col::Ts,
        (21, 16, 12),
        false,
        true,
        false,
        true,
        ["L362", "L363", "L368", "L369"],
    )
    .await;
}

/// `[from...to, from..to, from..., ..to]`.
async fn array(col: Col, keys: [&str; 6]) {
    let m = table().await;
    let zone = TimeZone::named(TZ).unwrap();
    with_zone(zone, async {
        let from = current(zone, (21, 16, 13));
        let to = zone.show(
            from.time().and_utc() - chrono::Duration::hours(i64::from(from.offset_hours()))
                + chrono::Duration::hours(1),
        );
        let (fs, ts) = (to_s(&from), to_s(&to));
        let expected = vec![
            PgRange::new(Bound::Included(from), Bound::Excluded(to)),
            PgRange::new(Bound::Included(from), Bound::Included(to)),
            PgRange::new(Bound::Included(from), Bound::Unbounded),
            PgRange::new(Bound::Unbounded, Bound::Included(to)),
        ];
        let assigned = vec![
            zone.parse_range(Some(&fs), Some(&ts), true),
            zone.parse_range(Some(&fs), Some(&ts), false),
            zone.parse_range(Some(&fs), None, true),
            zone.parse_range(None, Some(&ts), false),
        ];
        let literal = |v: &[ZonedRange]| {
            json!([
                rng(&v[0], true),
                rng(&v[1], false),
                rng(&v[2], true),
                rng(&v[3], false)
            ])
        };
        let zones = |v: &[ZonedRange], begin_key: &str, end_key: &str| {
            for r in v {
                if let Some(z) = zone_of(&Some(r.clone()), false) {
                    zone_is(begin_key, Some(z), zone);
                }
                if let Some(z) = zone_of(&Some(r.clone()), true) {
                    zone_is(end_key, Some(z), zone);
                }
            }
        };
        // The trace masks the instants, so the ranges are compared here too.
        // The new record's attribute, before the save.
        let new = ZoneRange::new();
        let held = match col {
            Col::Ts => new
                .set(ZoneRange::ts_ranges, Attr(assigned.clone()))
                .attribute(ZoneRange::ts_ranges)
                .map(|a| a.0),
            Col::Tstz => new
                .set(ZoneRange::tstz_ranges, Attr(assigned.clone()))
                .attribute(ZoneRange::tstz_ranges)
                .map(|a| a.0),
        };
        let held = held.unwrap();
        check(keys[0], &literal(&held));
        check_pair_equal(&format!("{}#0", keys[0]), &expected, &held);
        zones(&held, keys[1], keys[2]);
        let read = round_all(&m, col, assigned).await;
        check(keys[3], &literal(&read));
        check_pair_equal(&format!("{}#0", keys[3]), &expected, &read);
        zones(&read, keys[4], keys[5]);
    })
    .await;
}

#[tokio::test]
async fn adapters__postgresql__range__test_timezone_array_awareness_tzrange() {
    if rails_skipped() {
        return;
    }
    array(Col::Tstz, ["L243", "L245", "L246", "L252", "L254", "L255"]).await;
}

#[tokio::test]
async fn adapters__postgresql__range__test_timezone_array_awareness_tsrange() {
    if rails_skipped() {
        return;
    }
    array(Col::Ts, ["L385", "L387", "L388", "L394", "L396", "L397"]).await;
}

/// `time_string = "2017-09-26 07:30:59.132451 -0700"`: the microseconds survive the cast and the round trip.
#[tokio::test]
async fn adapters__postgresql__range__test_timezone_awareness_tsrange_preserve_usec() {
    if rails_skipped() {
        return;
    }
    let m = table().await;
    let zone = TimeZone::named(TZ).unwrap();
    with_zone(zone, async {
        let s = "2017-09-26 07:30:59.132451 -0700";
        let time = zone.parse(s).unwrap();
        check("L437", &(time.time().nanosecond() / 1000 > 0));
        let expected = PgRange::new(Bound::Included(time), Bound::Included(time));
        let assigned = zone.parse_range(Some(s), Some(s), false);
        let usec = |r: &ZonedRange| match r {
            PgRange::Bounded {
                lower: Bound::Included(t),
                ..
            } => i64::from(t.time().nanosecond() / 1000),
            _ => -1,
        };
        let new = ZoneRange::new().set(ZoneRange::ts_range, Attr(assigned.clone()));
        let held = new.attribute(ZoneRange::ts_range).map(|a| a.0);
        check("L440", &same(&expected, &held, false));
        zone_is("L441", zone_of(&held, false), zone);
        check("L442", &held.as_ref().map(usec));
        let read = round(&m, Col::Ts, assigned).await;
        check("L447", &same(&expected, &Some(read.clone()), false));
        zone_is("L448", zone_of(&Some(read.clone()), false), zone);
        check("L449", &usec(&read));
    })
    .await;
}
