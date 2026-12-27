//! `type/date_time_test.rb`.

use loco_orm::cast;
use loco_orm::exec::DefaultTimezone;
use loco_orm::multiparameter::{self, Part, Parts};
use loco_orm::types::{AttributeType, DateTimeAttr};
use loco_orm::zone::{with_zone_sync, TimeZone};
use loco_orm_conformance::oracle::check_held;
use loco_orm_conformance::prelude::*;

fn cast(text: &str) -> Option<NaiveDateTime> {
    DateTimeAttr::<6>::cast(text.into()).unwrap()
}

#[tokio::test]
async fn am__type__date_time__test_type_cast_datetime_and_timestamp() {
    let cx = Cx::active_model().await;
    check(
        "L10",
        &DateTimeAttr::<6>::cast(None::<&str>.into()).unwrap(),
    );
    check("L11", &cast(""));
    check("L12", &cast("  "));
    check("L13", &cast("ABC"));
    check("L14", &cast(&" ".repeat(129)));
    let now = cx.db().now().format("%FT%T").to_string();
    let back = cast(&now).unwrap().format("%FT%T").to_string();
    check_held("L17", &["assert_equal"], back == now);
}

#[tokio::test]
async fn am__type__date_time__test_string_to_time_with_timezone() {
    let _cx = Cx::active_model().await;
    for (key, zone) in [("L24", "UTC"), ("L24#1", "US/Eastern")] {
        with_zone_sync(TimeZone::named(zone).unwrap(), || {
            check(key, &cast("Wed, 04 Sep 2013 03:00:00 EAT"));
        });
    }
}

#[tokio::test]
async fn am__type__date_time__test_hash_to_time() {
    let _cx = Cx::active_model().await;
    let parts: Parts = (1..)
        .zip([2018, 10, 15].map(|n| Some(Part::Int(n))))
        .collect();
    let value = multiparameter::datetime("at", &parts, DefaultTimezone::Utc).unwrap();
    check("L31", &value);
}

/// The parts are keyed by number, so the wrong key is one.
#[tokio::test]
async fn am__type__date_time__test_hash_with_wrong_keys() {
    let _cx = Cx::active_model().await;
    let parts = Parts::from([(4, Some(Part::Int(1)))]);
    let refused = multiparameter::datetime("at", &parts, DefaultTimezone::Utc).unwrap_err();
    let message = "Provided hash {4=>1} doesn't contain necessary keys: [1, 2, 3]";
    check_held(
        "L36",
        &["assert_raises"],
        refused.to_string().contains(message),
    );
    // Rails' wrong key is `:a`; the rest of the sentence is compared.
    // The error of the attributes shows this one in a list.
    let refused = refused.to_string();
    let sentence = refused.find("Provided hash").zip(refused.find("])"));
    let sentence = sentence.map(|(from, to)| refused[from..=to].replace("{4=>1}", "{:a=>1}"));
    check("L37", &sentence);
}

#[tokio::test]
async fn am__type__date_time__test_serialize_cast_value_is_equivalent_to_serialize_after_cast() {
    let _cx = Cx::active_model().await;
    let text = "1999-12-31 12:34:56.789 -1000";
    let value = DateTimeAttr::<1>::cast(text.into()).unwrap().unwrap();
    check("L44", &DateTimeAttr::<1>::try_serialize(&value).unwrap());
}
