//! `loco_orm::zone` (XK, D3024): `Time.zone`, `TimeWithZone` and the zone-aware attribute types.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::types::Attr;
use loco_orm::zone::{current, with_zone, TimeZone, ZonedAttr, ZonedTimeAttr};

#[tokio::test]
async fn zone_is_ambient_per_scope_and_defaults_to_utc() {
    assert_eq!(current(), TimeZone::utc());
    let tokyo = TimeZone::named("Tokyo").unwrap();
    with_zone(tokyo, async {
        assert_eq!(current(), tokyo);
        let t = Attr::<ZonedAttr>::cast("2008-01-01 09:00:00")
            .unwrap()
            .unwrap()
            .0;
        assert_eq!(t.utc().to_rfc3339(), "2008-01-01T00:00:00+00:00");
        assert_eq!(t.time().to_string(), "2008-01-01 09:00:00");
    })
    .await;
    assert_eq!(current(), TimeZone::utc());
}

#[test]
fn parse_reads_the_zone_or_the_offset_written() {
    let pacific = TimeZone::named("Pacific Time (US & Canada)").unwrap();
    assert_eq!(
        pacific
            .parse("2008-01-01 00:00:00")
            .unwrap()
            .utc()
            .to_rfc3339(),
        "2008-01-01T08:00:00+00:00"
    );
    assert_eq!(
        pacific
            .parse("2008-01-01 00:00:00 +0100")
            .unwrap()
            .utc()
            .to_rfc3339(),
        "2007-12-31T23:00:00+00:00"
    );
    assert_eq!(
        pacific
            .parse("Tue Jan 01 00:00:00 2008")
            .unwrap()
            .utc()
            .to_rfc3339(),
        "2008-01-01T08:00:00+00:00"
    );
    assert!(pacific.parse("ABC").is_none());
    assert!(pacific.parse(" ").is_none());
    // the clocks go forward at 02:00 on 2016-03-13: 02:30 moves on by the gap
    assert_eq!(
        pacific
            .parse("2016-03-13 02:30:00")
            .unwrap()
            .utc()
            .to_rfc3339(),
        "2016-03-13T10:30:00+00:00"
    );
}

#[test]
fn numeric_zone_is_rails_first_named_zone_with_that_offset() {
    // `TimeZone[-8]` is a named zone at -8, shown at -8 in January; `TimeZone[0]` a named zone at 0.
    let t = TimeZone::hours(-8).show("2008-01-01T00:00:00Z".parse().unwrap());
    assert_eq!(t.offset_hours(), -8);
    assert_eq!(
        TimeZone::hours(0)
            .show("2008-01-01T00:00:00Z".parse().unwrap())
            .offset_hours(),
        0
    );
}

#[tokio::test]
async fn time_of_day_is_on_2000_01_01_in_the_zone() {
    let pacific = TimeZone::named("Pacific Time (US & Canada)").unwrap();
    with_zone(pacific, async {
        let t = Attr::<ZonedTimeAttr>::cast("10:00:00").unwrap().unwrap().0;
        assert_eq!(t.utc().to_rfc3339(), "2000-01-01T18:00:00+00:00");
        assert!(Attr::<ZonedTimeAttr>::cast("").unwrap().is_none());
        assert!(Attr::<ZonedTimeAttr>::cast("ABC").unwrap().is_none());
    })
    .await;
}
