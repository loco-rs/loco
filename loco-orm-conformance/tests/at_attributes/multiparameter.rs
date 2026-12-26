//! `multiparameter_attributes_test.rb`: `topic.attributes = {"written_on(1i)" => "2004", ..}` (D2214). The assembly is
//! `loco_orm::multiparameter`; a port assigns the pairs and checks the value that comes back.
use chrono::{Datelike, Timelike};
use loco_orm::multiparameter::{self, Tz, Zone};
use loco_orm::{DefaultTimezone, Error};
use loco_orm_conformance::models::Topic;
use loco_orm_conformance::oracle::check_held;
use loco_orm_conformance::prelude::*;
use std::ops::Not;

const UTC: Zone = Zone::Default(DefaultTimezone::Utc);
const LOCAL: Zone = Zone::Default(DefaultTimezone::Local);

/// `with_timezone_config zone: -28800`: `Time.zone = -28800` is the first zone at that offset, "Pacific Time (US & Canada)".
const fn pacific() -> Tz {
    Tz::America__Los_Angeles
}

fn pairs<'a>(p: &[(&'a str, &'a str)]) -> Vec<(&'a str, &'a str)> {
    p.to_vec()
}

fn dated(day: [&'static str; 3]) -> Vec<(&'static str, &'static str)> {
    vec![
        ("last_read(1i)", day[0]),
        ("last_read(2i)", day[1]),
        ("last_read(3i)", day[2]),
    ]
}

fn written(parts: &[&'static str]) -> Vec<(&'static str, &'static str)> {
    const KEYS: [&str; 6] = [
        "written_on(1i)",
        "written_on(2i)",
        "written_on(3i)",
        "written_on(4i)",
        "written_on(5i)",
        "written_on(6i)",
    ];
    parts
        .iter()
        .enumerate()
        .map(|(i, v)| (KEYS[i], *v))
        .collect()
}

/// The error of an assignment, the way `assert_raise(MultiparameterAssignmentErrors)` sees it.
fn failed<T: std::fmt::Debug>(
    r: Result<T, multiparameter::Errors>,
) -> (loco_orm::Result<T>, Option<String>) {
    let attribute = r
        .as_ref()
        .err()
        .and_then(|e| e.0.first())
        .map(|e| e.attribute.clone());
    (r.map_err(multiparameter::Errors::into_error), attribute)
}

/// `assert_equal address, customer.address`: the class of the comparison, so an unequal pair is recorded as unequal.
struct Same(bool);

impl Ser for Same {
    fn ser(&self) -> serde_json::Value {
        serde_json::json!({ "__opaque": if self.0 { "Address" } else { "Unequal" } })
    }
}

#[derive(Debug, Clone, PartialEq)]
struct Address {
    street: Option<String>,
    city: Option<String>,
    country: Option<String>,
}

fn address(values: Vec<Option<String>>) -> Address {
    let mut it = values.into_iter();
    Address {
        street: it.next().flatten(),
        city: it.next().flatten(),
        country: it.next().flatten(),
    }
}

/// The value object as Rails recorded it.
fn address_object(address: &Address) -> serde_json::Value {
    serde_json::json!({
        "__object": "Address",
        "ivars": {
            "@street": address.street,
            "@city": address.city,
            "@country": address.country,
        },
    })
}

fn the_address() -> Address {
    Address {
        street: Some("The Street".into()),
        city: Some("The City".into()),
        country: Some("The Country".into()),
    }
}

#[tokio::test]
async fn multiparameter_attributes__test_multiparameter_attributes_on_date() {
    let _cx = Cx::new(&[]).await;
    let last_read =
        multiparameter::assign_date("last_read", dated(["2004", "6", "24"])).expect("assign");
    check("L16", &last_read);
}

#[tokio::test]
async fn multiparameter_attributes__test_multiparameter_attributes_on_date_with_empty_year() {
    let _cx = Cx::new(&[]).await;
    let last_read =
        multiparameter::assign_date("last_read", dated(["", "6", "24"])).expect("assign");
    check("L23", &last_read);
}

#[tokio::test]
async fn multiparameter_attributes__test_multiparameter_attributes_on_date_with_empty_month() {
    let _cx = Cx::new(&[]).await;
    let last_read =
        multiparameter::assign_date("last_read", dated(["2004", "", "24"])).expect("assign");
    check("L30", &last_read);
}

#[tokio::test]
async fn multiparameter_attributes__test_multiparameter_attributes_on_date_with_empty_day() {
    let _cx = Cx::new(&[]).await;
    let last_read =
        multiparameter::assign_date("last_read", dated(["2004", "6", ""])).expect("assign");
    check("L37", &last_read);
}

#[tokio::test]
async fn multiparameter_attributes__test_multiparameter_attributes_on_date_with_empty_day_and_year()
{
    let _cx = Cx::new(&[]).await;
    let last_read = multiparameter::assign_date("last_read", dated(["", "6", ""])).expect("assign");
    check("L44", &last_read);
}

#[tokio::test]
async fn multiparameter_attributes__test_multiparameter_attributes_on_date_with_empty_day_and_month(
) {
    let _cx = Cx::new(&[]).await;
    let last_read =
        multiparameter::assign_date("last_read", dated(["2004", "", ""])).expect("assign");
    check("L51", &last_read);
}

#[tokio::test]
async fn multiparameter_attributes__test_multiparameter_attributes_on_date_with_empty_year_and_month(
) {
    let _cx = Cx::new(&[]).await;
    let last_read =
        multiparameter::assign_date("last_read", dated(["", "", "24"])).expect("assign");
    check("L58", &last_read);
}

#[tokio::test]
async fn multiparameter_attributes__test_multiparameter_attributes_on_date_with_all_empty() {
    let _cx = Cx::new(&[]).await;
    let last_read = multiparameter::assign_date("last_read", dated(["", "", ""])).expect("assign");
    check("L65", &last_read);
}

#[tokio::test]
async fn multiparameter_attributes__test_multiparameter_attributes_on_time() {
    let _cx = Cx::new(&[]).await;
    let written_on = multiparameter::assign_datetime(
        "written_on",
        written(&["2004", "6", "24", "16", "24", "00"]),
        LOCAL,
    )
    .expect("assign")
    .expect("a time");
    check("L76", &written_on.instant());
}

/// The pairs of the parts at positions 4..: for a test that names no date part.
fn written_keys(parts: &[&'static str]) -> Vec<(&'static str, &'static str)> {
    const KEYS: [&str; 3] = ["written_on(4i)", "written_on(5i)", "written_on(6i)"];
    let keys = if parts.len() == 6 {
        return written(parts);
    } else {
        KEYS
    };
    parts
        .iter()
        .enumerate()
        .map(|(i, v)| (keys[i.min(2)], *v))
        .collect()
}

#[tokio::test]
async fn multiparameter_attributes__test_multiparameter_attributes_on_time_with_no_date() {
    let _cx = Cx::new(&[]).await;
    let (result, attribute) = failed(multiparameter::assign_datetime(
        "written_on",
        written_keys(&["16", "24", "00"]),
        UTC,
    ));
    check_err("L81", &result);
    check("L88", &attribute.expect("an error"));
}

#[tokio::test]
async fn multiparameter_attributes__test_multiparameter_attributes_on_time_with_invalid_time_params(
) {
    let _cx = Cx::new(&[]).await;
    let (result, attribute) = failed(multiparameter::assign_datetime(
        "written_on",
        written_keys(&["2004", "6", "24", "2004", "36", "64"]),
        UTC,
    ));
    check_err("L92", &result);
    check("L100", &attribute.expect("an error"));
}

#[tokio::test]
async fn multiparameter_attributes__test_multiparameter_attributes_on_time_with_old_date() {
    let _cx = Cx::new(&[]).await;
    let written_on = multiparameter::assign_datetime(
        "written_on",
        written(&["1850", "6", "24", "16", "24", "00"]),
        UTC,
    )
    .expect("assign")
    .expect("a time");
    check(
        "L111",
        &written_on.wall().format("%Y-%m-%d %H:%M:%S").to_string(),
    );
}

#[tokio::test]
async fn multiparameter_attributes__test_multiparameter_attributes_on_time_will_raise_on_big_time_if_missing_date_parts(
) {
    let _cx = Cx::new(&[]).await;
    let (result, attribute) = failed(multiparameter::assign_datetime(
        "written_on",
        written_keys(&["16", "24"]),
        UTC,
    ));
    check_err("L115", &result);
    check("L122", &attribute.expect("an error"));
}

#[tokio::test]
async fn multiparameter_attributes__test_multiparameter_attributes_on_time_with_raise_on_small_time_if_missing_date_parts(
) {
    let _cx = Cx::new(&[]).await;
    let (result, attribute) = failed(multiparameter::assign_datetime(
        "written_on",
        written_keys(&["16", "12", "02"]),
        UTC,
    ));
    check_err("L126", &result);
    check("L133", &attribute.expect("an error"));
}

#[tokio::test]
async fn multiparameter_attributes__test_multiparameter_attributes_on_time_will_ignore_hour_if_missing(
) {
    let _cx = Cx::new(&[]).await;
    let pairs = vec![
        ("written_on(1i)", "2004"),
        ("written_on(2i)", "12"),
        ("written_on(3i)", "12"),
        ("written_on(5i)", "12"),
        ("written_on(6i)", "02"),
    ];
    let written_on = multiparameter::assign_datetime("written_on", pairs, LOCAL)
        .expect("assign")
        .expect("a time");
    check("L144", &written_on.instant());
}

#[tokio::test]
async fn multiparameter_attributes__test_multiparameter_attributes_on_time_will_ignore_hour_if_blank(
) {
    let _cx = Cx::new(&[]).await;
    let written_on =
        multiparameter::assign_datetime("written_on", written(&["", "", "", "", "12", "02"]), UTC)
            .expect("assign");
    check("L155", &written_on.map(|t| t.instant()));
}

#[tokio::test]
async fn multiparameter_attributes__test_multiparameter_attributes_on_time_will_ignore_date_if_empty(
) {
    let _cx = Cx::new(&[]).await;
    let written_on =
        multiparameter::assign_datetime("written_on", written(&["", "", "", "16", "24"]), UTC)
            .expect("assign");
    check("L165", &written_on.map(|t| t.instant()));
}

#[tokio::test]
async fn multiparameter_attributes__test_multiparameter_attributes_on_time_with_seconds_will_ignore_date_if_empty(
) {
    let _cx = Cx::new(&[]).await;
    let written_on = multiparameter::assign_datetime(
        "written_on",
        written(&["", "", "", "16", "12", "02"]),
        UTC,
    )
    .expect("assign");
    check("L175", &written_on.map(|t| t.instant()));
}

#[tokio::test]
async fn multiparameter_attributes__test_multiparameter_attributes_on_time_with_utc() {
    let _cx = Cx::new(&[]).await;
    let written_on = multiparameter::assign_datetime(
        "written_on",
        written(&["2004", "6", "24", "16", "24", "00"]),
        UTC,
    )
    .expect("assign")
    .expect("a time");
    check("L186", &written_on.instant());
}

#[tokio::test]
async fn multiparameter_attributes__test_multiparameter_attributes_on_time_with_time_zone_aware_attributes(
) {
    let _cx = Cx::new(&[]).await;
    let written_on = multiparameter::assign_datetime(
        "written_on",
        written(&["2004", "6", "24", "16", "24", "00"]),
        Zone::Aware(pacific()),
    )
    .expect("assign")
    .expect("a time");
    check("L199", &written_on.instant());
    check("L200", &written_on.wall().and_utc());
    check_held(
        "L201",
        &["assert_equal"],
        written_on.time_zone() == Some(pacific()),
    );
}

#[tokio::test]
async fn multiparameter_attributes__test_multiparameter_attributes_on_time_with_time_zone_aware_attributes_and_invalid_time_params(
) {
    let _cx = Cx::new(&[]).await;
    let written_on = multiparameter::assign_datetime(
        "written_on",
        vec![
            ("written_on(1i)", "2004"),
            ("written_on(2i)", ""),
            ("written_on(3i)", ""),
        ],
        Zone::Aware(pacific()),
    )
    .expect("assign");
    check("L215", &written_on.map(|t| t.instant()));
}

#[tokio::test]
async fn multiparameter_attributes__test_multiparameter_attributes_on_time_with_time_zone_aware_attributes_false(
) {
    let _cx = Cx::new(&[]).await;
    let written_on = multiparameter::assign_datetime(
        "written_on",
        written(&["2004", "6", "24", "16", "24", "00"]),
        LOCAL,
    )
    .expect("assign")
    .expect("a time");
    check("L229", &written_on.instant());
    check("L230", &written_on.time_zone().is_none());
}

#[tokio::test]
async fn multiparameter_attributes__test_multiparameter_attributes_on_time_with_skip_time_zone_conversion_for_attributes(
) {
    let _cx = Cx::new(&[]).await;
    let written_on = multiparameter::assign_datetime(
        "written_on",
        written(&["2004", "6", "24", "16", "24", "00"]),
        UTC,
    )
    .expect("assign")
    .expect("a time");
    check("L244", &written_on.instant());
    check("L245", &written_on.time_zone().is_none());
}

#[tokio::test]
async fn multiparameter_attributes__test_multiparameter_attributes_on_time_only_column_with_time_zone_aware_attributes_does_not_do_time_zone_conversion(
) {
    let _cx = Cx::new(&[]).await;
    let pairs = vec![
        ("bonus_time(1i)", "2000"),
        ("bonus_time(2i)", "1"),
        ("bonus_time(3i)", "1"),
        ("bonus_time(4i)", "16"),
        ("bonus_time(5i)", "24"),
    ];
    let bonus_time = multiparameter::assign_time("bonus_time", pairs, Zone::Aware(pacific()))
        .expect("assign")
        .expect("a time");
    check("L261", &bonus_time.instant());
    check("L262", &bonus_time.is_utc().not());
    let blank = vec![
        ("written_on(1i)", "2000"),
        ("written_on(2i)", ""),
        ("written_on(3i)", ""),
        ("written_on(4i)", ""),
        ("written_on(5i)", ""),
    ];
    let written_on = multiparameter::assign_datetime("written_on", blank, Zone::Aware(pacific()))
        .expect("assign");
    check("L269", &written_on.map(|t| t.instant()));
}

#[tokio::test]
async fn multiparameter_attributes__test_multiparameter_attributes_setting_time_attribute() {
    let _cx = Cx::new(&[]).await;
    let bonus_time = multiparameter::assign_time(
        "bonus_time",
        vec![("bonus_time(4i)", "01"), ("bonus_time(5i)", "05")],
        UTC,
    )
    .expect("assign")
    .expect("a time")
    .wall();
    check("L277", &i64::from(bonus_time.hour()));
    check("L278", &i64::from(bonus_time.minute()));
}

#[tokio::test]
async fn multiparameter_attributes__test_multiparameter_attributes_on_time_with_empty_seconds() {
    let _cx = Cx::new(&[]).await;
    let written_on = multiparameter::assign_datetime(
        "written_on",
        written(&["2004", "6", "24", "16", "24", ""]),
        LOCAL,
    )
    .expect("assign")
    .expect("a time");
    check("L289", &written_on.instant());
}

#[tokio::test]
async fn multiparameter_attributes__test_multiparameter_attributes_setting_date_attribute() {
    let _cx = Cx::new(&[]).await;
    let pairs = vec![
        ("written_on(1i)", "1952"),
        ("written_on(2i)", "3"),
        ("written_on(3i)", "11"),
    ];
    let written_on = multiparameter::assign_datetime("written_on", pairs, UTC)
        .expect("assign")
        .expect("a time")
        .wall();
    check("L295", &i64::from(written_on.year()));
    check("L296", &i64::from(written_on.month()));
    check("L297", &i64::from(written_on.day()));
}

#[tokio::test]
async fn multiparameter_attributes__test_create_with_multiparameter_attributes_setting_date_attribute(
) {
    let _cx = Cx::new(&[]).await;
    let pairs = vec![
        ("written_on(1i)", "1952"),
        ("written_on(2i)", "3"),
        ("written_on(3i)", "11"),
    ];
    let written_on = multiparameter::assign_datetime("written_on", pairs, UTC)
        .expect("assign")
        .expect("a time")
        .wall();
    check("L302", &i64::from(written_on.year()));
    check("L303", &i64::from(written_on.month()));
    check("L304", &i64::from(written_on.day()));
}

#[tokio::test]
async fn multiparameter_attributes__test_multiparameter_attributes_setting_date_and_time_attribute()
{
    let _cx = Cx::new(&[]).await;
    let pairs = vec![
        ("written_on(1i)", "1952"),
        ("written_on(2i)", "3"),
        ("written_on(3i)", "11"),
        ("written_on(4i)", "13"),
        ("written_on(5i)", "55"),
    ];
    let written_on = multiparameter::assign_datetime("written_on", pairs, UTC)
        .expect("assign")
        .expect("a time")
        .wall();
    check("L314", &i64::from(written_on.year()));
    check("L315", &i64::from(written_on.month()));
    check("L316", &i64::from(written_on.day()));
    check("L317", &i64::from(written_on.hour()));
    check("L318", &i64::from(written_on.minute()));
}

#[tokio::test]
async fn multiparameter_attributes__test_create_with_multiparameter_attributes_setting_date_and_time_attribute(
) {
    let _cx = Cx::new(&[]).await;
    let pairs = vec![
        ("written_on(1i)", "1952"),
        ("written_on(2i)", "3"),
        ("written_on(3i)", "11"),
        ("written_on(4i)", "13"),
        ("written_on(5i)", "55"),
    ];
    let written_on = multiparameter::assign_datetime("written_on", pairs, UTC)
        .expect("assign")
        .expect("a time")
        .wall();
    check("L328", &i64::from(written_on.year()));
    check("L329", &i64::from(written_on.month()));
    check("L330", &i64::from(written_on.day()));
    check("L331", &i64::from(written_on.hour()));
    check("L332", &i64::from(written_on.minute()));
}

#[tokio::test]
async fn multiparameter_attributes__test_multiparameter_attributes_setting_time_but_not_date_on_date_field(
) {
    let _cx = Cx::new(&[]).await;
    let (result, _) = failed(multiparameter::assign_datetime(
        "written_on",
        vec![("written_on(4i)", "13"), ("written_on(5i)", "55")],
        UTC,
    ));
    check_err("L336", &result);
}

#[tokio::test]
async fn multiparameter_attributes__test_multiparameter_assignment_of_aggregation() {
    let _cx = Cx::new(&[]).await;
    let values = multiparameter::assign_composed(
        "address",
        vec![
            ("address(1)", "The Street"),
            ("address(2)", "The City"),
            ("address(3)", "The Country"),
        ],
        3,
    )
    .expect("assign")
    .expect("values");
    let address = address(values);
    check(
        "L346",
        &(address == the_address()).then(|| address_object(&address)),
    );
}

#[tokio::test]
async fn multiparameter_attributes__test_multiparameter_assignment_of_aggregation_out_of_order() {
    let _cx = Cx::new(&[]).await;
    let values = multiparameter::assign_composed(
        "address",
        vec![
            ("address(3)", "The Country"),
            ("address(2)", "The City"),
            ("address(1)", "The Street"),
        ],
        3,
    )
    .expect("assign")
    .expect("values");
    let address = address(values);
    check(
        "L354",
        &(address == the_address()).then(|| address_object(&address)),
    );
}

#[tokio::test]
async fn multiparameter_attributes__test_multiparameter_assignment_of_aggregation_with_missing_values(
) {
    let _cx = Cx::new(&[]).await;
    let (result, attribute) = failed(multiparameter::assign_composed(
        "address",
        vec![("address(2)", "The City"), ("address(3)", "The Country")],
        3,
    ));
    check_err("L358", &result);
    check("L364", &attribute.expect("an error"));
}

#[tokio::test]
async fn multiparameter_attributes__test_multiparameter_assignment_of_aggregation_with_blank_values(
) {
    let _cx = Cx::new(&[]).await;
    let values = multiparameter::assign_composed(
        "address",
        vec![
            ("address(1)", ""),
            ("address(2)", "The City"),
            ("address(3)", "The Country"),
        ],
        3,
    )
    .expect("assign")
    .expect("values");
    check("L372", &address_object(&address(values)));
}

#[tokio::test]
async fn multiparameter_attributes__test_multiparameter_assignment_of_aggregation_with_large_index()
{
    let _cx = Cx::new(&[]).await;
    let (result, attribute) = failed(multiparameter::assign_composed(
        "address",
        vec![
            ("address(1)", "The Street"),
            ("address(2)", "The City"),
            ("address(3000)", "The Country"),
        ],
        3,
    ));
    check_err("L376", &result);
    check("L383", &attribute.expect("an error"));
}

#[tokio::test]
async fn multiparameter_attributes__test_multiparameter_assigned_attributes_did_not_come_from_user()
{
    let _cx = Cx::new(&[]).await;
    let written_on = multiparameter::assign_datetime(
        "written_on",
        written(&["1952", "3", "11", "13", "55"]),
        UTC,
    )
    .expect("assign")
    .expect("a time");
    let cast =
        loco_orm::types::cast::Casted::assembled("1952-03-11 13:55:00", Some(written_on.wall()));
    check("L394", &!cast.came_from_user());
}

/// `assert_equal Time.zone, topic.written_on.time_zone`.
struct ZoneIs(bool);

impl Ser for ZoneIs {
    fn ser(&self) -> serde_json::Value {
        serde_json::json!({ "__opaque": if self.0 { "ActiveSupport::TimeZone" } else { "Unequal" } })
    }
}

// ---- rows of other files that assign multiparameter attributes (base_test, type/time_test) ----

/// `assert_instance_of ::Time, value`: the class the oracle records.
struct TimeClass;

impl Ser for TimeClass {
    fn ser(&self) -> serde_json::Value {
        serde_json::json!({ "__class": "Time" })
    }
}

/// `Topic.new("written_on(4i)" => "16", ..)`: no date part, so one error on `written_on`.
#[tokio::test]
async fn base__test_initialize_with_invalid_attribute() {
    let _cx = Cx::new(&[]).await;
    let (result, attribute) = failed(multiparameter::assign_datetime(
        "written_on",
        written_keys(&["16", "24", "00"]),
        UTC,
    ));
    check_err("L362", &result);
    let errors =
        multiparameter::assign_datetime("written_on", written_keys(&["16", "24", "00"]), UTC)
            .unwrap_err();
    check("L367", &i64::try_from(errors.0.len()).unwrap());
    check("L368", &attribute.expect("an error"));
}

/// `with_timezone_config default: :utc`: `Topic.new("bonus_time(1i)" => "2000", ..)`.
#[tokio::test]
async fn base__test_utc_as_time_zone_and_new() {
    let _cx = Cx::new(&[]).await;
    let bonus_time = multiparameter::assign_time(
        "bonus_time",
        vec![
            ("bonus_time(1i)", "2000"),
            ("bonus_time(2i)", "1"),
            ("bonus_time(3i)", "1"),
            ("bonus_time(4i)", "10"),
            ("bonus_time(5i)", "35"),
            ("bonus_time(6i)", "50"),
        ],
        UTC,
    )
    .expect("assign")
    .expect("a time");
    check("L563", &bonus_time.instant());
}

/// `Topic.new(bonus_time: { 4 => 10, 5 => 30 })`: the date of a `time` column is 2000-01-01, before and after a save and a reload.
#[tokio::test]
async fn type__time__test_default_year_is_correct() {
    let cx = Cx::new(&["topics"]).await;
    let tx = cx.tx().await;
    let stamp = multiparameter::assign_time(
        "bonus_time",
        vec![("bonus_time(4i)", "10"), ("bonus_time(5i)", "30")],
        UTC,
    )
    .expect("assign")
    .expect("a time");
    let time = stamp.wall().time();
    check("L13", &stamp.wall());
    check("L14", &TimeClass);
    let saved = Topic::new()
        .set(Topic::bonus_time, time)
        .create()
        .on(&tx)
        .await
        .unwrap();
    check("L18", &saved.bonus_time);
    check("L19", &TimeClass);
    let reloaded = Topic::find(saved.id).on(&tx).await.unwrap();
    check("L23", &reloaded.bonus_time);
    check("L24", &TimeClass);
}
