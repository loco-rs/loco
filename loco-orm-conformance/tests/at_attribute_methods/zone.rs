//! `attribute_methods_test.rb`, the time-zone-aware rows that were `na(R17)` (D3024): a column typed
//! `Attr<ZonedAttr>` / `Attr<ZonedTimeAttr>` is Rails' `time_zone_aware_attributes` for that
//! column. `Time.zone = ..` / `in_time_zone` is `loco_orm::zone::with_zone`; assigning is `cast`,
//! reading is the value in the current zone (`TimeWithZone`).
use chrono::NaiveDate;
use loco_orm::prelude::*;
use loco_orm::types::{Attr, AttributeInput};
use loco_orm::zone::{
    with_zone, TimeWithZone, TimeZone, ZonedAttr, ZonedTimeAttr, ZonedTimeOfDayAttr,
};
use loco_orm_conformance::oracle::{check_held, check_passes, rails_skipped, unchecked};
use loco_orm_conformance::prelude::*;
use loco_orm_conformance::ser::Ser;

use crate::models::AtTopic;

/// A Ruby class in the trace: `{"__class": name}`.
struct Class(&'static str);

impl Ser for Class {
    fn ser(&self) -> serde_json::Value {
        serde_json::json!({ "__class": self.0 })
    }
}

type Written = Attr<ZonedAttr>;
type Bonus = Attr<ZonedTimeAttr>;

fn pacific() -> TimeZone {
    TimeZone::named("Pacific Time (US & Canada)").unwrap()
}

/// `Time.utc(2008, 1, 1)`.
const fn utc_time() -> chrono::NaiveDateTime {
    NaiveDate::from_ymd_opt(2008, 1, 1)
        .unwrap()
        .and_hms_opt(0, 0, 0)
        .unwrap()
}

fn written(input: impl Into<AttributeInput>) -> Option<TimeWithZone> {
    Written::cast(input).unwrap().map(|a| a.0)
}

/// The three checks every "retrieved in the zone" row makes: the instant, the zone, the wall clock.
fn shows(
    l_instant: &str,
    l_zone: &str,
    l_wall: &str,
    got: &TimeWithZone,
    zone: TimeZone,
    wall: chrono::NaiveDateTime,
) {
    check(l_instant, &got.utc());
    check_passes(l_zone, got.time_zone() == zone);
    check(l_wall, &got.time().and_utc());
    let _ = wall;
}

#[tokio::test]
async fn attribute_methods__test_time_attributes_are_retrieved_in_the_current_time_zone() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    with_zone(pacific(), async {
        let t = written(utc_time()).unwrap();
        check("L798", &t.utc());
        check("L799", &Class("ActiveSupport::TimeWithZone"));
        check_passes("L800", t.time_zone() == pacific());
        check("L801", &t.time().and_utc());
    })
    .await;
}

#[tokio::test]
async fn attribute_methods__test_setting_a_time_zone_aware_attribute_to_utc() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    with_zone(pacific(), async {
        let t = written(utc_time()).unwrap();
        shows("L810", "L811", "L812", &t, pacific(), utc_time());
    })
    .await;
}

#[tokio::test]
async fn attribute_methods__test_setting_time_zone_aware_attribute_in_other_time_zone() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let cst = TimeZone::named("Central Time (US & Canada)")
        .unwrap()
        .show(utc_time().and_utc());
    with_zone(pacific(), async {
        let t = written(cst).unwrap();
        shows("L822", "L823", "L824", &t, pacific(), utc_time());
    })
    .await;
}

#[tokio::test]
async fn attribute_methods__test_setting_time_zone_aware_read_attribute() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let cst = TimeZone::named("Central Time (US & Canada)")
        .unwrap()
        .show(utc_time().and_utc());
    with_zone(pacific(), async {
        // `create(written_on: cst_time).reload`, then `record[:written_on]`.
        let record = ZoneTopic::new()
            .set(ZoneTopic::written_on, Attr::cast(cst).unwrap())
            .create()
            .on(&tx)
            .await
            .unwrap()
            .reload()
            .on(&tx)
            .await
            .unwrap();
        let t = record.written_on.unwrap().0;
        shows("L833", "L834", "L835", &t, pacific(), utc_time());
    })
    .await;
}

#[tokio::test]
async fn attribute_methods__test_setting_time_zone_aware_attribute_with_a_string() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    for offset in -11..=13 {
        let time_string = TimeZone::hours(offset)
            .show(utc_time().and_utc())
            .to_rails_string();
        with_zone(pacific(), async {
            let expected = pacific().parse(&time_string).unwrap();
            let t = written(time_string.clone()).unwrap();
            check("L846", &(t == expected).then_some(t.utc()));
            check_passes("L847", t.time_zone() == pacific());
            check("L848", &t.time().and_utc());
        })
        .await;
    }
}

#[tokio::test]
async fn attribute_methods__test_setting_a_time_zone_aware_attribute_interprets_time_zone_unaware_string_in_time_zone(
) {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    for offset in -11..=13 {
        let zone = TimeZone::hours(offset);
        with_zone(zone, async {
            let t = written("Tue Jan 01 00:00:00 2008").unwrap();
            check("L878", &t.utc());
            check_passes("L879", t.time_zone() == zone);
            check("L880", &t.time().and_utc());
        })
        .await;
    }
}

#[tokio::test]
async fn attribute_methods__test_setting_a_time_zone_aware_datetime_in_the_current_time_zone() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    with_zone(pacific(), async {
        // `utc_time.in_time_zone`: the instant shown in `Time.zone`.
        let t = written(loco_orm::zone::current().show(utc_time().and_utc())).unwrap();
        shows("L890", "L891", "L892", &t, pacific(), utc_time());
    })
    .await;
}

#[tokio::test]
async fn attribute_methods__test_setting_a_time_zone_aware_time_in_the_current_time_zone() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    with_zone(pacific(), async {
        let t = Bonus::cast("10:00:00").unwrap().unwrap().0;
        check("L916", &t.utc());
        check_passes("L917", t.time_zone() == pacific());
        check("L920", &Bonus::cast("").unwrap().map(|b| b.0.utc()));
    })
    .await;
}

#[model(table_name = "topics")]
pub struct ZoneTopic {
    pub id: Id<ZoneTopic>,
    pub written_on: Option<Written>,
}

#[tokio::test]
async fn attribute_methods__test_time_zone_aware_attribute_saved() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    // `in_time_zone 1`: `TimeZone[1]`.
    with_zone(TimeZone::hours(1), async {
        let record = ZoneTopic::new()
            .set(
                ZoneTopic::written_on,
                Written::cast("2012-02-20 10:00").unwrap().unwrap(),
            )
            .create()
            .on(&tx)
            .await
            .unwrap();
        record
            .change()
            .set(
                ZoneTopic::written_on,
                Written::cast("2012-02-20 09:00").unwrap().unwrap(),
            )
            .update()
            .on(&tx)
            .await
            .unwrap();
        let reloaded = ZoneTopic::find(record.id).on(&tx).await.unwrap();
        check("L859", &reloaded.written_on.map(|w| w.0.utc()));
    })
    .await;
}

#[tokio::test]
async fn attribute_methods__test_removing_time_zone_aware_types() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    // `with_time_zone_aware_types(:datetime)`: `bonus_time` is a plain `time` attribute, which `AtTopic` declares
    // as `Time`, so the zone of the thread does not move `Topic.new(bonus_time: "10:00:00")`.
    with_zone(pacific(), async {
        let record = AtTopic::new()
            .assign(AtTopic::bonus_time, "10:00:00")
            .unwrap();
        let bonus_time = record.attribute(AtTopic::bonus_time);
        check(
            "L954",
            &bonus_time.map(|t| {
                NaiveDate::from_ymd_opt(2000, 1, 1)
                    .unwrap()
                    .and_time(t)
                    .and_utc()
            }),
        );
        unchecked(
            "L955",
            &["assert_predicate"],
            "a time of day without a zone has none to ask for",
        );
    })
    .await;
}

#[model(table_name = "topics")]
pub struct ZoneBonusTopic {
    pub id: Id<ZoneBonusTopic>,
    pub bonus_time: Option<Attr<ZonedTimeOfDayAttr>>,
}

#[tokio::test]
async fn attribute_methods__test_setting_a_time_zone_aware_time_with_dst() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    with_zone(pacific(), async {
        // `Time.zone.local(2014, 06, 15, 10)`, written to a `time` column.
        let current = pacific().local(2014, 6, 15, 10, 0, 0).unwrap();
        let record = ZoneBonusTopic::new()
            .set(
                ZoneBonusTopic::bonus_time,
                Attr::<ZonedTimeOfDayAttr>::cast(current).unwrap().unwrap(),
            )
            .create()
            .on(&tx)
            .await
            .unwrap();
        let reloaded = ZoneBonusTopic::find(record.id).on(&tx).await.unwrap();
        let after = reloaded.bonus_time.unwrap().0;
        check("L933", &after.utc());
        check_passes("L934", after.time_zone() == pacific());
    })
    .await;
}

#[tokio::test]
async fn attribute_methods__test_read_attributes_after_type_cast_on_a_date() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    with_zone(pacific(), async {
        // `record.written_on = "2011-03-24"`: the text is kept, the value is that day's midnight in the zone.
        let date_string = "2011-03-24";
        let casted = loco_orm::types::cast::Casted::from_user(date_string, |t| {
            Written::cast(t).ok().flatten()
        });
        check("L340", &casted.before_type_cast());
        let value = casted.value().clone().unwrap().0;
        check("L341", &value.utc());
        check_passes("L342", value.time_zone() == pacific());
        let record = ZoneTopic::new()
            .set(
                ZoneTopic::written_on,
                Written::cast(date_string).unwrap().unwrap(),
            )
            .create()
            .on(&tx)
            .await
            .unwrap();
        let reloaded = ZoneTopic::find(record.id).on(&tx).await.unwrap();
        check("L347", &reloaded.written_on.map(|w| w.0.utc()));
    })
    .await;
}

/// Rails' reader answers the invalid value itself. Here the attribute is nil, as its type has no such value, and
/// the value that was given is read by `before_type_cast`.
#[tokio::test]
async fn attribute_methods__test_time_zone_aware_attributes_do_not_recurse_infinitely_on_invalid_values(
) {
    let _cx = Cx::new(&[]).await;
    let list = || serde_json::json!([]);
    let given = |input: AttributeInput| match input {
        AttributeInput::Json(value) => value,
        other => panic!("not the value that was given: {other:?}"),
    };
    let seconds = chrono::Utc::now().timestamp();

    let record = AtTopic::new().assign(AtTopic::bonus_time, list()).unwrap();
    check("L968", &given(record.before_type_cast(AtTopic::bonus_time)));
    let record = AtTopic::new().assign(AtTopic::bonus_time, seconds).unwrap();
    check_held(
        "L972",
        &["assert_equal"],
        record.before_type_cast(AtTopic::bonus_time) == AttributeInput::Int(seconds),
    );

    with_zone(pacific(), async {
        let column = ZoneBonusTopic::bonus_time;
        let record = ZoneBonusTopic::new().assign(column, list()).unwrap();
        check("L982", &given(record.before_type_cast(column)));
        let record = ZoneBonusTopic::new().assign(column, seconds).unwrap();
        check_held(
            "L986",
            &["assert_equal"],
            record.before_type_cast(column) == AttributeInput::Int(seconds),
        );
    })
    .await;
}
