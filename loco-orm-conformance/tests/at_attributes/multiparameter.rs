//! `multiparameter_attributes_test.rb`: `topic.attributes = {"written_on(1i)" => "2004", ..}` (D2214). The assembly is
//! `loco_orm::multiparameter`, one attribute at a time; a port sets the value on the topic and reads the attribute.
use chrono::{Datelike, NaiveDateTime, Timelike};
use loco_orm::multiparameter::{self, Tz, Zone};
use loco_orm::types::Attr;
use loco_orm::zone::{with_zone, TimeZone, Zoned, ZonedTimeOfDayAttr};
use loco_orm::{AggregateInfo, Composed, ComposedWrite, DefaultTimezone, Error, NewRow, Part};
use loco_orm_conformance::ar::assoc::q3::Customer;
use loco_orm_conformance::models::Topic;
use loco_orm_conformance::oracle::{check_held, unchecked};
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

/// `Address` (`customer.rb`), whose parts can each be nil.
#[derive(Debug, Clone, PartialEq)]
struct Address {
    street: Option<String>,
    city: Option<String>,
    country: Option<String>,
}

impl Composed<Customer> for Address {
    fn matches(&self) -> Cond<Customer> {
        Cond::all_of([
            Customer::address_street.is_not_distinct_from(self.street.clone()),
            Customer::address_city.is_not_distinct_from(self.city.clone()),
            Customer::address_country.is_not_distinct_from(self.country.clone()),
        ])
    }
    fn blank() -> Cond<Customer> {
        Cond::all_of([
            Customer::address_street.is_null(),
            Customer::address_city.is_null(),
            Customer::address_country.is_null(),
        ])
    }
    fn compose(row: &Customer) -> Option<Self> {
        let address = Self {
            street: row.address_street.clone(),
            city: row.address_city.clone(),
            country: row.address_country.clone(),
        };
        let blank = address.street.is_none() && address.city.is_none() && address.country.is_none();
        (!blank).then_some(address)
    }
    fn aggregate() -> AggregateInfo {
        AggregateInfo::new::<Customer, Self>("address")
            .map(Customer::address_street, "street")
            .map(Customer::address_city, "city")
            .map(Customer::address_country, "country")
            .allow_nil()
    }
}

impl ComposedWrite<Customer> for Address {
    fn decompose(&self) -> Vec<Part<Customer>> {
        let street = self.street.clone().map_or_else(
            || Part::null(Customer::address_street),
            |v| Part::new(Customer::address_street, v),
        );
        let city = self.city.clone().map_or_else(
            || Part::null(Customer::address_city),
            |v| Part::new(Customer::address_city, v),
        );
        let country = self.country.clone().map_or_else(
            || Part::null(Customer::address_country),
            |v| Part::new(Customer::address_country, v),
        );
        vec![street, city, country]
    }
}

/// `customer.attributes = pairs`, then the customer. Rails' is `Customer.new`; this one is stored, which an
/// assignment does not see.
async fn customer(tx: &Transaction<'_>, pairs: Pairs) -> Result<Customer, multiparameter::Errors> {
    let customer = Customer::new().create().on(tx).await.expect("customer");
    let Some(values) = multiparameter::assign_composed("address", pairs, 3)? else {
        return Ok(customer);
    };
    let mut values = values.into_iter();
    let address = Address {
        street: values.next().flatten(),
        city: values.next().flatten(),
        country: values.next().flatten(),
    };
    let assigned = customer.change().compose(&address);
    Ok(assigned.unsaved().expect("one record"))
}

type Pairs = Vec<(&'static str, &'static str)>;

/// `Topic.find(1)`.
async fn first(tx: &Transaction<'_>) -> Topic {
    Topic::find(Id::new(1)).on(tx).await.expect("topic")
}

/// `topic.attributes = {"last_read(1i)" => ..}`, then the topic.
async fn read_on(tx: &Transaction<'_>, day: [&'static str; 3]) -> Topic {
    let last_read = multiparameter::assign_date("last_read", dated(day)).expect("assign");
    let assigned = first(tx).await.change().set(Topic::last_read, last_read);
    assigned.unsaved().expect("one record")
}

/// `topic.attributes = {"written_on(1i)" => ..}`, then the topic: the column keeps the UTC reading.
async fn topic(
    tx: &Transaction<'_>,
    pairs: Pairs,
    zone: Zone,
) -> Result<Topic, multiparameter::Errors> {
    let topic = first(tx).await;
    let written_on = multiparameter::assign_datetime("written_on", pairs, zone)?;
    let assigned = topic.change().set(
        Topic::written_on,
        written_on.map(|t| t.instant().naive_utc()),
    );
    Ok(assigned.unsaved().expect("one record"))
}

/// `topic.written_on` as the instant it is.
fn instant(topic: &Topic) -> Option<Timestamp> {
    topic.written_on.map(|t| t.and_utc())
}

/// `topics` under `time_zone_aware_attributes`: `written_on` is read in `Time.zone`.
#[model(table_name = "topics")]
struct AwareTopic {
    id: Id<AwareTopic>,
    written_on: Option<Zoned>,
}

/// `topic.attributes = pairs` on an aware topic, in the current zone.
async fn aware(tx: &Transaction<'_>, pairs: Pairs) -> AwareTopic {
    let topic = AwareTopic::find(Id::new(1)).on(tx).await.expect("topic");
    let written_on = multiparameter::assign_datetime("written_on", pairs, Zone::Aware(pacific()));
    let written_on = written_on.expect("assign").map(|t| t.instant().naive_utc());
    let written_on = written_on.and_then(|t| Zoned::cast(t).expect("cast"));
    let assigned = topic.change().set(AwareTopic::written_on, written_on);
    assigned.unsaved().expect("one record")
}

/// `written_on` from its parts, a new topic's.
fn plain(parts: &[&'static str]) -> Option<NaiveDateTime> {
    let written_on = multiparameter::assign_datetime("written_on", written(parts), UTC);
    written_on.expect("assign").map(|t| t.wall())
}

/// `Time.zone = -28800`.
fn zone() -> TimeZone {
    TimeZone::named("Pacific Time (US & Canada)").expect("zone")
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
    let cx = Cx::new(&["topics"]).await;
    let tx = cx.tx().await;
    check("L16", &read_on(&tx, ["2004", "6", "24"]).await.last_read);
}

#[tokio::test]
async fn multiparameter_attributes__test_multiparameter_attributes_on_date_with_empty_year() {
    let cx = Cx::new(&["topics"]).await;
    let tx = cx.tx().await;
    check("L23", &read_on(&tx, ["", "6", "24"]).await.last_read);
}

#[tokio::test]
async fn multiparameter_attributes__test_multiparameter_attributes_on_date_with_empty_month() {
    let cx = Cx::new(&["topics"]).await;
    let tx = cx.tx().await;
    check("L30", &read_on(&tx, ["2004", "", "24"]).await.last_read);
}

#[tokio::test]
async fn multiparameter_attributes__test_multiparameter_attributes_on_date_with_empty_day() {
    let cx = Cx::new(&["topics"]).await;
    let tx = cx.tx().await;
    check("L37", &read_on(&tx, ["2004", "6", ""]).await.last_read);
}

#[tokio::test]
async fn multiparameter_attributes__test_multiparameter_attributes_on_date_with_empty_day_and_year()
{
    let cx = Cx::new(&["topics"]).await;
    let tx = cx.tx().await;
    check("L44", &read_on(&tx, ["", "6", ""]).await.last_read);
}

#[tokio::test]
async fn multiparameter_attributes__test_multiparameter_attributes_on_date_with_empty_day_and_month(
) {
    let cx = Cx::new(&["topics"]).await;
    let tx = cx.tx().await;
    check("L51", &read_on(&tx, ["2004", "", ""]).await.last_read);
}

#[tokio::test]
async fn multiparameter_attributes__test_multiparameter_attributes_on_date_with_empty_year_and_month(
) {
    let cx = Cx::new(&["topics"]).await;
    let tx = cx.tx().await;
    check("L58", &read_on(&tx, ["", "", "24"]).await.last_read);
}

#[tokio::test]
async fn multiparameter_attributes__test_multiparameter_attributes_on_date_with_all_empty() {
    let cx = Cx::new(&["topics"]).await;
    let tx = cx.tx().await;
    check("L65", &read_on(&tx, ["", "", ""]).await.last_read);
}

#[tokio::test]
async fn multiparameter_attributes__test_multiparameter_attributes_on_time() {
    let cx = Cx::new(&["topics"]).await;
    let tx = cx.tx().await;
    let topic = topic(&tx, written(&["2004", "6", "24", "16", "24", "00"]), LOCAL)
        .await
        .expect("assign");
    check("L76", &instant(&topic));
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
    let cx = Cx::new(&["topics"]).await;
    let tx = cx.tx().await;
    let (result, attribute) = failed(topic(&tx, written_keys(&["16", "24", "00"]), UTC).await);
    check_err("L81", &result);
    check("L88", &attribute.expect("an error"));
}

#[tokio::test]
async fn multiparameter_attributes__test_multiparameter_attributes_on_time_with_invalid_time_params(
) {
    let cx = Cx::new(&["topics"]).await;
    let tx = cx.tx().await;
    let (result, attribute) = failed(
        topic(
            &tx,
            written_keys(&["2004", "6", "24", "2004", "36", "64"]),
            UTC,
        )
        .await,
    );
    check_err("L92", &result);
    check("L100", &attribute.expect("an error"));
}

#[tokio::test]
async fn multiparameter_attributes__test_multiparameter_attributes_on_time_with_old_date() {
    let cx = Cx::new(&["topics"]).await;
    let tx = cx.tx().await;
    let parts = written(&["1850", "6", "24", "16", "24", "00"]);
    let topic = topic(&tx, parts, UTC).await.expect("assign");
    let text = topic.written_on.map(|t| t.format("%Y-%m-%d %H:%M:%S"));
    check("L111", &text.map(|t| t.to_string()));
}

#[tokio::test]
async fn multiparameter_attributes__test_multiparameter_attributes_on_time_will_raise_on_big_time_if_missing_date_parts(
) {
    let cx = Cx::new(&["topics"]).await;
    let tx = cx.tx().await;
    let (result, attribute) = failed(topic(&tx, written_keys(&["16", "24"]), UTC).await);
    check_err("L115", &result);
    check("L122", &attribute.expect("an error"));
}

#[tokio::test]
async fn multiparameter_attributes__test_multiparameter_attributes_on_time_with_raise_on_small_time_if_missing_date_parts(
) {
    let cx = Cx::new(&["topics"]).await;
    let tx = cx.tx().await;
    let (result, attribute) = failed(topic(&tx, written_keys(&["16", "12", "02"]), UTC).await);
    check_err("L126", &result);
    check("L133", &attribute.expect("an error"));
}

#[tokio::test]
async fn multiparameter_attributes__test_multiparameter_attributes_on_time_will_ignore_hour_if_missing(
) {
    let cx = Cx::new(&["topics"]).await;
    let tx = cx.tx().await;
    let pairs = vec![
        ("written_on(1i)", "2004"),
        ("written_on(2i)", "12"),
        ("written_on(3i)", "12"),
        ("written_on(5i)", "12"),
        ("written_on(6i)", "02"),
    ];
    let topic = topic(&tx, pairs, LOCAL).await.expect("assign");
    check("L144", &instant(&topic));
}

#[tokio::test]
async fn multiparameter_attributes__test_multiparameter_attributes_on_time_will_ignore_hour_if_blank(
) {
    let cx = Cx::new(&["topics"]).await;
    let tx = cx.tx().await;
    let topic = topic(&tx, written(&["", "", "", "", "12", "02"]), UTC)
        .await
        .expect("assign");
    check("L155", &instant(&topic));
}

#[tokio::test]
async fn multiparameter_attributes__test_multiparameter_attributes_on_time_will_ignore_date_if_empty(
) {
    let cx = Cx::new(&["topics"]).await;
    let tx = cx.tx().await;
    let topic = topic(&tx, written(&["", "", "", "16", "24"]), UTC)
        .await
        .expect("assign");
    check("L165", &instant(&topic));
}

#[tokio::test]
async fn multiparameter_attributes__test_multiparameter_attributes_on_time_with_seconds_will_ignore_date_if_empty(
) {
    let cx = Cx::new(&["topics"]).await;
    let tx = cx.tx().await;
    let topic = topic(&tx, written(&["", "", "", "16", "12", "02"]), UTC)
        .await
        .expect("assign");
    check("L175", &instant(&topic));
}

#[tokio::test]
async fn multiparameter_attributes__test_multiparameter_attributes_on_time_with_utc() {
    let cx = Cx::new(&["topics"]).await;
    let tx = cx.tx().await;
    let topic = topic(&tx, written(&["2004", "6", "24", "16", "24", "00"]), UTC)
        .await
        .expect("assign");
    check("L186", &instant(&topic));
}

#[tokio::test]
async fn multiparameter_attributes__test_multiparameter_attributes_on_time_with_time_zone_aware_attributes(
) {
    let cx = Cx::new(&["topics"]).await;
    let tx = cx.tx().await;
    with_zone(zone(), async {
        let parts = written(&["2004", "6", "24", "16", "24", "00"]);
        let written_on = aware(&tx, parts).await.written_on.expect("a time").0;
        check("L199", &written_on.utc());
        check("L200", &written_on.time().and_utc());
        check_held("L201", &["assert_equal"], written_on.time_zone() == zone());
    })
    .await;
}

#[tokio::test]
async fn multiparameter_attributes__test_multiparameter_attributes_on_time_with_time_zone_aware_attributes_and_invalid_time_params(
) {
    let cx = Cx::new(&["topics"]).await;
    let tx = cx.tx().await;
    with_zone(zone(), async {
        let parts = written(&["2004", "", ""]);
        let written_on = aware(&tx, parts).await.written_on;
        check("L215", &written_on.map(|t| t.0.utc()));
    })
    .await;
}

#[tokio::test]
async fn multiparameter_attributes__test_multiparameter_attributes_on_time_with_time_zone_aware_attributes_false(
) {
    let cx = Cx::new(&["topics"]).await;
    let tx = cx.tx().await;
    // `Time.zone` is set and the attribute is not aware of it: a `NaiveDateTime` column.
    with_zone(zone(), async {
        let parts = written(&["2004", "6", "24", "16", "24", "00"]);
        let topic = topic(&tx, parts, LOCAL).await.expect("assign");
        check("L229", &instant(&topic));
    })
    .await;
    unchecked(
        "L230",
        &["refute_respond_to"],
        "a `NaiveDateTime` has no `time_zone`: a call to it does not compile",
    );
}

#[tokio::test]
async fn multiparameter_attributes__test_multiparameter_attributes_on_time_with_skip_time_zone_conversion_for_attributes(
) {
    let cx = Cx::new(&["topics"]).await;
    let tx = cx.tx().await;
    // A model says it per attribute: `Topic::written_on` is a plain column, `AwareTopic::written_on` a zoned one.
    with_zone(zone(), async {
        let parts = written(&["2004", "6", "24", "16", "24", "00"]);
        let topic = topic(&tx, parts, UTC).await.expect("assign");
        check("L244", &instant(&topic));
    })
    .await;
    unchecked(
        "L245",
        &["refute_respond_to"],
        "a `NaiveDateTime` has no `time_zone`: a call to it does not compile",
    );
}

#[tokio::test]
async fn multiparameter_attributes__test_multiparameter_attributes_on_time_only_column_with_time_zone_aware_attributes_does_not_do_time_zone_conversion(
) {
    let cx = Cx::new(&["topics"]).await;
    let tx = cx.tx().await;
    with_zone(zone(), async {
        let pairs = vec![
            ("bonus_time(1i)", "2000"),
            ("bonus_time(2i)", "1"),
            ("bonus_time(3i)", "1"),
            ("bonus_time(4i)", "16"),
            ("bonus_time(5i)", "24"),
        ];
        let bonus_time = multiparameter::assign_time("bonus_time", pairs, Zone::Aware(pacific()));
        let bonus_time = bonus_time.expect("assign").map(|t| t.instant().naive_utc());
        let bonus_time = bonus_time.and_then(|t| Attr::cast(t).expect("cast"));
        // Read as it is assigned: a record keeps what the `time` column would, which has no date to carry the day
        // that 16:24 in this zone reaches in UTC.
        let bonus_time: Attr<ZonedTimeOfDayAttr> = bonus_time.expect("a time");
        let bonus_time = bonus_time.0;
        check("L261", &bonus_time.utc());
        check("L262", &(bonus_time.offset_hours() != 0));
        let topic = aware(&tx, written(&["2000", "", "", "", ""])).await;
        check("L269", &topic.written_on.map(|t| t.0.utc()));
    })
    .await;
}

#[tokio::test]
async fn multiparameter_attributes__test_multiparameter_attributes_setting_time_attribute() {
    let cx = Cx::new(&["topics"]).await;
    let tx = cx.tx().await;
    let pairs = vec![("bonus_time(4i)", "01"), ("bonus_time(5i)", "05")];
    let bonus_time = multiparameter::assign_time("bonus_time", pairs, UTC).expect("assign");
    let topic = Topic::new().set(Topic::bonus_time, bonus_time.map(|t| t.wall().time()));
    let topic = topic.unsaved(&tx).await.expect("new");
    let bonus_time = topic.get(Topic::bonus_time).expect("a time");
    check("L277", &i64::from(bonus_time.hour()));
    check("L278", &i64::from(bonus_time.minute()));
}

#[tokio::test]
async fn multiparameter_attributes__test_multiparameter_attributes_on_time_with_empty_seconds() {
    let cx = Cx::new(&["topics"]).await;
    let tx = cx.tx().await;
    let topic = topic(&tx, written(&["2004", "6", "24", "16", "24", ""]), LOCAL)
        .await
        .expect("assign");
    check("L289", &instant(&topic));
}

#[tokio::test]
async fn multiparameter_attributes__test_multiparameter_attributes_setting_date_attribute() {
    let cx = Cx::new(&["topics"]).await;
    let tx = cx.tx().await;
    let new = Topic::new().set(Topic::written_on, plain(&["1952", "3", "11"]));
    let topic = new.unsaved(&tx).await.expect("new");
    let written_on = topic.get(Topic::written_on).expect("a time");
    check("L295", &i64::from(written_on.year()));
    check("L296", &i64::from(written_on.month()));
    check("L297", &i64::from(written_on.day()));
}

#[tokio::test]
async fn multiparameter_attributes__test_create_with_multiparameter_attributes_setting_date_attribute(
) {
    let cx = Cx::new(&["topics"]).await;
    let tx = cx.tx().await;
    let new = Topic::new().set(Topic::written_on, plain(&["1952", "3", "11"]));
    let topic = Topic::query()
        .create_with(new)
        .build(Topic::new())
        .unsaved(&tx)
        .await
        .expect("new");
    let written_on = topic.get(Topic::written_on).expect("a time");
    check("L302", &i64::from(written_on.year()));
    check("L303", &i64::from(written_on.month()));
    check("L304", &i64::from(written_on.day()));
}

#[tokio::test]
async fn multiparameter_attributes__test_multiparameter_attributes_setting_date_and_time_attribute()
{
    let cx = Cx::new(&["topics"]).await;
    let tx = cx.tx().await;
    let new = Topic::new().set(Topic::written_on, plain(&["1952", "3", "11", "13", "55"]));
    let topic = new.unsaved(&tx).await.expect("new");
    let written_on = topic.get(Topic::written_on).expect("a time");
    check("L314", &i64::from(written_on.year()));
    check("L315", &i64::from(written_on.month()));
    check("L316", &i64::from(written_on.day()));
    check("L317", &i64::from(written_on.hour()));
    check("L318", &i64::from(written_on.minute()));
}

#[tokio::test]
async fn multiparameter_attributes__test_create_with_multiparameter_attributes_setting_date_and_time_attribute(
) {
    let cx = Cx::new(&["topics"]).await;
    let tx = cx.tx().await;
    let new = Topic::new().set(Topic::written_on, plain(&["1952", "3", "11", "13", "55"]));
    let topic = Topic::query()
        .create_with(new)
        .build(Topic::new())
        .unsaved(&tx)
        .await
        .expect("new");
    let written_on = topic.get(Topic::written_on).expect("a time");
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
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let customer = customer(
        &tx,
        vec![
            ("address(1)", "The Street"),
            ("address(2)", "The City"),
            ("address(3)", "The Country"),
        ],
    )
    .await
    .expect("assign");
    let address = Address::compose(&customer).expect("an address");
    check(
        "L346",
        &(address == the_address()).then(|| address_object(&address)),
    );
}

#[tokio::test]
async fn multiparameter_attributes__test_multiparameter_assignment_of_aggregation_out_of_order() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let customer = customer(
        &tx,
        vec![
            ("address(3)", "The Country"),
            ("address(2)", "The City"),
            ("address(1)", "The Street"),
        ],
    )
    .await
    .expect("assign");
    let address = Address::compose(&customer).expect("an address");
    check(
        "L354",
        &(address == the_address()).then(|| address_object(&address)),
    );
}

#[tokio::test]
async fn multiparameter_attributes__test_multiparameter_assignment_of_aggregation_with_missing_values(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let (result, attribute) = failed(
        customer(
            &tx,
            vec![("address(2)", "The City"), ("address(3)", "The Country")],
        )
        .await,
    );
    check_err("L358", &result);
    check("L364", &attribute.expect("an error"));
}

#[tokio::test]
async fn multiparameter_attributes__test_multiparameter_assignment_of_aggregation_with_blank_values(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let customer = customer(
        &tx,
        vec![
            ("address(1)", ""),
            ("address(2)", "The City"),
            ("address(3)", "The Country"),
        ],
    )
    .await
    .expect("assign");
    let address = Address::compose(&customer).expect("an address");
    check("L372", &address_object(&address));
}

#[tokio::test]
async fn multiparameter_attributes__test_multiparameter_assignment_of_aggregation_with_large_index()
{
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let (result, attribute) = failed(
        customer(
            &tx,
            vec![
                ("address(1)", "The Street"),
                ("address(2)", "The City"),
                ("address(3000)", "The Country"),
            ],
        )
        .await,
    );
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
    // A typed record does not keep where a value came from, so this asks the cast, not the topic.
    let cast =
        loco_orm::types::cast::Casted::assembled("1952-03-11 13:55:00", Some(written_on.wall()));
    check("L394", &!cast.came_from_user());
}

// ---- rows of other files that assign multiparameter attributes (base_test, type/time_test) ----

/// `Topic.new("written_on(4i)" => "16", ..)`: no date part, so one error on `written_on`.
#[tokio::test]
async fn base__test_initialize_with_invalid_attribute() {
    let cx = Cx::new(&["topics"]).await;
    let tx = cx.tx().await;
    let (result, attribute) = failed(topic(&tx, written_keys(&["16", "24", "00"]), UTC).await);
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
    let new = || Topic::new().set(Topic::bonus_time, stamp.wall().time());
    let topic = new().unsaved(&tx).await.unwrap();
    check("L13", &topic.get(Topic::bonus_time));
    for class in ["L14", "L19", "L24"] {
        unchecked(
            class,
            &["assert_instance_of"],
            "`bonus_time` is an `Option<NaiveTime>` by its type, before and after a save",
        );
    }
    let saved = new().create().on(&tx).await.unwrap();
    check("L18", &saved.bonus_time);
    let reloaded = Topic::find(saved.id).on(&tx).await.unwrap();
    check("L23", &reloaded.bonus_time);
}
