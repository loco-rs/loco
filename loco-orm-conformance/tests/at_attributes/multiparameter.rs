//! `multiparameter_attributes_test.rb`: `topic.attributes = {"written_on(1i)" => "2004", ..}` (D2214) is `assign_parts` on a
//! record's changes or a new record, and `assign_composed_parts` for a value object.
use chrono::{Datelike, Timelike};
use loco_orm::types::Attr;
use loco_orm::zone::{with_zone, TimeZone, Zoned, ZonedTimeOfDayAttr};
use loco_orm::{AggregateInfo, Column, Composed, ComposedParts, ComposedWrite, Part};
use loco_orm_conformance::ar::assoc::q3::Customer;
use loco_orm_conformance::models::Topic;
use loco_orm_conformance::oracle::{check_held, unchecked};
use loco_orm_conformance::prelude::*;

const FIXTURES: &[&str] = &["topics"];

type Pairs = Vec<(&'static str, &'static str)>;
type ZonedTime = Attr<ZonedTimeOfDayAttr>;

/// `Topic` whose column holds an instant. Its parts are read as UTC under `default_timezone = :local` too. Rails' run had its
/// process at UTC, so its local time is the same.
#[model(table_name = "topics")]
struct LocalTopic {
    id: Id<LocalTopic>,
    written_on: Option<Timestamp>,
}

/// `Topic` with `time_zone_aware_attributes`. `Topic` itself has columns without a zone, whatever `Time.zone` is
/// (`skip_time_zone_conversion_for_attributes`).
#[model(table_name = "topics")]
struct AwareTopic {
    id: Id<AwareTopic>,
    written_on: Option<Zoned>,
    bonus_time: Option<ZonedTime>,
}

/// `with_timezone_config zone: -28800`: the first zone at that offset.
fn pacific() -> TimeZone {
    TimeZone::named("Pacific Time (US & Canada)").unwrap()
}

/// The pairs `name(1i)`, `name(2i)`, ..
const WRITTEN_ON: [&str; 6] = [
    "written_on(1i)",
    "written_on(2i)",
    "written_on(3i)",
    "written_on(4i)",
    "written_on(5i)",
    "written_on(6i)",
];

fn dated(day: [&'static str; 3]) -> Pairs {
    let keys = ["last_read(1i)", "last_read(2i)", "last_read(3i)"];
    keys.into_iter().zip(day).collect()
}

fn written(parts: &[&'static str]) -> Pairs {
    WRITTEN_ON.into_iter().zip(parts.iter().copied()).collect()
}

/// The pairs from position 4 on: no date part.
fn written_time(parts: &[&'static str]) -> Pairs {
    let keys = WRITTEN_ON.into_iter().skip(3);
    keys.zip(parts.iter().copied()).collect()
}

/// `topic = Topic.find(1); topic.attributes = pairs; topic.last_read`.
async fn last_read(cx: &Cx, day: [&'static str; 3]) -> Option<Date> {
    let tx = cx.tx().await;
    let topic = Topic::find(1).on(&tx).await.unwrap();
    let topic = topic
        .change()
        .assign_parts(Topic::last_read, dated(day))
        .unwrap();
    topic.attribute(Topic::last_read)
}

/// `topic = Topic.find(1); topic.attributes = pairs; topic.written_on`.
async fn written_on(cx: &Cx, pairs: Pairs) -> loco_orm::Result<Option<NaiveDateTime>> {
    let tx = cx.tx().await;
    let topic = Topic::find(1).on(&tx).await.unwrap();
    let topic = topic.change().assign_parts(Topic::written_on, pairs)?;
    Ok(topic.attribute(Topic::written_on))
}

/// A connection under `default_timezone = :local`, in a process at UTC as Rails' run was.
async fn local() -> Cx {
    Cx::in_zone(FIXTURES, "UTC").await
}

/// [`written_on`] under `default_timezone = :local`.
async fn written_on_local(cx: &Cx, pairs: Pairs) -> Option<Timestamp> {
    let tx = cx.tx().await;
    let topic = LocalTopic::find(1).on(&tx).await.unwrap();
    let topic = topic
        .change()
        .assign_parts(LocalTopic::written_on, pairs)
        .unwrap();
    topic.attribute(LocalTopic::written_on)
}

/// `Topic.new(pairs).written_on`.
fn new_topic(pairs: Pairs) -> loco_orm::Result<Option<NaiveDateTime>> {
    let topic = Topic::new().assign_parts(Topic::written_on, pairs)?;
    Ok(topic.attribute(Topic::written_on))
}

/// `ex.errors[0].attribute`.
fn first_attribute<T>(result: &loco_orm::Result<T>) -> Option<String> {
    match result {
        Err(loco_orm::Error::MultiparameterAssignment(errors)) => {
            errors.0.first().map(|e| e.attribute.clone())
        }
        _ => None,
    }
}

/// `Address` (`customer.rb`): `composed_of :address, mapping: [%w(address_street street), ..], allow_nil: true`.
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
        let nil = address.street.is_none() && address.city.is_none() && address.country.is_none();
        (!nil).then_some(address)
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
        fn part<C>(column: C, value: Option<&String>) -> Part<Customer>
        where
            C: Column<Model = Customer, Type = String, Null = loco_orm::__private::Nullable>
                + loco_orm::write::Assignable,
        {
            value.map_or_else(|| Part::null(column), |v| Part::new(column, v.clone()))
        }
        vec![
            part(Customer::address_street, self.street.as_ref()),
            part(Customer::address_city, self.city.as_ref()),
            part(Customer::address_country, self.country.as_ref()),
        ]
    }
}

/// `Address.new(*values)`.
impl ComposedParts<Customer> for Address {
    const PARTS: usize = 3;
    fn from_parts(parts: Vec<Option<String>>) -> Self {
        let mut parts = parts.into_iter();
        Self {
            street: parts.next().flatten(),
            city: parts.next().flatten(),
            country: parts.next().flatten(),
        }
    }
}

/// The value object as Rails recorded it.
impl Ser for Address {
    fn ser(&self) -> serde_json::Value {
        serde_json::json!({
            "__object": "Address",
            "ivars": {
                "@street": self.street,
                "@city": self.city,
                "@country": self.country,
            },
        })
    }
}

/// `customer.attributes = pairs; customer.address`. An aggregate is assigned to a stored record, so the customer
/// is created with no address, where Rails has a new one.
async fn customer_address(cx: &Cx, pairs: Pairs) -> loco_orm::Result<Option<Address>> {
    let tx = cx.tx().await;
    let customer = Customer::new().create().on(&tx).await?;
    let change = customer
        .change()
        .assign_composed_parts::<Address, _, _>(pairs)?;
    Ok(change.composed::<Address>())
}

#[tokio::test]
async fn multiparameter_attributes__test_multiparameter_attributes_on_date() {
    let cx = Cx::new(FIXTURES).await;
    check("L16", &last_read(&cx, ["2004", "6", "24"]).await);
}

#[tokio::test]
async fn multiparameter_attributes__test_multiparameter_attributes_on_date_with_empty_year() {
    let cx = Cx::new(FIXTURES).await;
    check("L23", &last_read(&cx, ["", "6", "24"]).await);
}

#[tokio::test]
async fn multiparameter_attributes__test_multiparameter_attributes_on_date_with_empty_month() {
    let cx = Cx::new(FIXTURES).await;
    check("L30", &last_read(&cx, ["2004", "", "24"]).await);
}

#[tokio::test]
async fn multiparameter_attributes__test_multiparameter_attributes_on_date_with_empty_day() {
    let cx = Cx::new(FIXTURES).await;
    check("L37", &last_read(&cx, ["2004", "6", ""]).await);
}

#[tokio::test]
async fn multiparameter_attributes__test_multiparameter_attributes_on_date_with_empty_day_and_year()
{
    let cx = Cx::new(FIXTURES).await;
    check("L44", &last_read(&cx, ["", "6", ""]).await);
}

#[tokio::test]
async fn multiparameter_attributes__test_multiparameter_attributes_on_date_with_empty_day_and_month(
) {
    let cx = Cx::new(FIXTURES).await;
    check("L51", &last_read(&cx, ["2004", "", ""]).await);
}

#[tokio::test]
async fn multiparameter_attributes__test_multiparameter_attributes_on_date_with_empty_year_and_month(
) {
    let cx = Cx::new(FIXTURES).await;
    check("L58", &last_read(&cx, ["", "", "24"]).await);
}

#[tokio::test]
async fn multiparameter_attributes__test_multiparameter_attributes_on_date_with_all_empty() {
    let cx = Cx::new(FIXTURES).await;
    check("L65", &last_read(&cx, ["", "", ""]).await);
}

#[tokio::test]
async fn multiparameter_attributes__test_multiparameter_attributes_on_time() {
    let cx = local().await;
    let written_on = written_on_local(&cx, written(&["2004", "6", "24", "16", "24", "00"])).await;
    check("L76", &written_on);
}

#[tokio::test]
async fn multiparameter_attributes__test_multiparameter_attributes_on_time_with_no_date() {
    let cx = Cx::new(FIXTURES).await;
    let result = written_on(&cx, written_time(&["16", "24", "00"])).await;
    check_err("L81", &result);
    check("L88", &first_attribute(&result));
}

#[tokio::test]
async fn multiparameter_attributes__test_multiparameter_attributes_on_time_with_invalid_time_params(
) {
    let cx = Cx::new(FIXTURES).await;
    let result = written_on(&cx, written(&["2004", "6", "24", "2004", "36", "64"])).await;
    check_err("L92", &result);
    check("L100", &first_attribute(&result));
}

#[tokio::test]
async fn multiparameter_attributes__test_multiparameter_attributes_on_time_with_old_date() {
    let cx = Cx::new(FIXTURES).await;
    let pairs = written(&["1850", "6", "24", "16", "24", "00"]);
    let written_on = written_on(&cx, pairs).await.unwrap().unwrap();
    check("L111", &written_on.format("%Y-%m-%d %H:%M:%S").to_string());
}

#[tokio::test]
async fn multiparameter_attributes__test_multiparameter_attributes_on_time_will_raise_on_big_time_if_missing_date_parts(
) {
    let cx = Cx::new(FIXTURES).await;
    let result = written_on(&cx, written_time(&["16", "24"])).await;
    check_err("L115", &result);
    check("L122", &first_attribute(&result));
}

#[tokio::test]
async fn multiparameter_attributes__test_multiparameter_attributes_on_time_with_raise_on_small_time_if_missing_date_parts(
) {
    let cx = Cx::new(FIXTURES).await;
    let result = written_on(&cx, written_time(&["16", "12", "02"])).await;
    check_err("L126", &result);
    check("L133", &first_attribute(&result));
}

#[tokio::test]
async fn multiparameter_attributes__test_multiparameter_attributes_on_time_will_ignore_hour_if_missing(
) {
    let cx = local().await;
    let mut pairs = written(&["2004", "12", "12", "", "12", "02"]);
    pairs.remove(3);
    check("L144", &written_on_local(&cx, pairs).await);
}

#[tokio::test]
async fn multiparameter_attributes__test_multiparameter_attributes_on_time_will_ignore_hour_if_blank(
) {
    let cx = Cx::new(FIXTURES).await;
    let written_on = written_on(&cx, written(&["", "", "", "", "12", "02"])).await;
    check("L155", &written_on.unwrap());
}

#[tokio::test]
async fn multiparameter_attributes__test_multiparameter_attributes_on_time_will_ignore_date_if_empty(
) {
    let cx = Cx::new(FIXTURES).await;
    let written_on = written_on(&cx, written(&["", "", "", "16", "24"])).await;
    check("L165", &written_on.unwrap());
}

#[tokio::test]
async fn multiparameter_attributes__test_multiparameter_attributes_on_time_with_seconds_will_ignore_date_if_empty(
) {
    let cx = Cx::new(FIXTURES).await;
    let written_on = written_on(&cx, written(&["", "", "", "16", "12", "02"])).await;
    check("L175", &written_on.unwrap());
}

#[tokio::test]
async fn multiparameter_attributes__test_multiparameter_attributes_on_time_with_utc() {
    let cx = Cx::new(FIXTURES).await;
    let written_on = written_on(&cx, written(&["2004", "6", "24", "16", "24", "00"])).await;
    check("L186", &written_on.unwrap());
}

#[tokio::test]
async fn multiparameter_attributes__test_multiparameter_attributes_on_time_with_time_zone_aware_attributes(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    with_zone(pacific(), async {
        let topic = AwareTopic::find(1).on(&tx).await.unwrap();
        let pairs = written(&["2004", "6", "24", "16", "24", "00"]);
        let topic = topic
            .change()
            .assign_parts(AwareTopic::written_on, pairs)
            .unwrap();
        let written_on = topic.attribute(AwareTopic::written_on);
        let written_on = written_on.unwrap().0;
        check("L199", &written_on.utc());
        check("L200", &written_on.time());
        check_held(
            "L201",
            &["assert_equal"],
            written_on.time_zone() == loco_orm::zone::current()
                && written_on.time_zone() == pacific(),
        );
    })
    .await;
}

#[tokio::test]
async fn multiparameter_attributes__test_multiparameter_attributes_on_time_with_time_zone_aware_attributes_and_invalid_time_params(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    with_zone(pacific(), async {
        let topic = AwareTopic::find(1).on(&tx).await.unwrap();
        let pairs = written(&["2004", "", ""]);
        let topic = topic
            .change()
            .assign_parts(AwareTopic::written_on, pairs)
            .unwrap();
        let written_on = topic.attribute(AwareTopic::written_on);
        check("L215", &written_on.map(|t| t.0.utc()));
    })
    .await;
}

#[tokio::test]
async fn multiparameter_attributes__test_multiparameter_attributes_on_time_with_time_zone_aware_attributes_false(
) {
    let cx = local().await;
    // `Time.zone` is set, and the column is not a zone-aware one.
    let pairs = written(&["2004", "6", "24", "16", "24", "00"]);
    let written_on = with_zone(pacific(), written_on_local(&cx, pairs)).await;
    check("L229", &written_on);
    // `assert_not_respond_to written_on, :time_zone`
    unchecked(
        "L230",
        &["refute_respond_to"],
        "a `Timestamp` has no time zone to ask for: the call does not compile",
    );
}

#[tokio::test]
async fn multiparameter_attributes__test_multiparameter_attributes_on_time_with_skip_time_zone_conversion_for_attributes(
) {
    let cx = Cx::new(FIXTURES).await;
    // `Time.zone` is set, and `Topic` declares `written_on` without a zone.
    let pairs = written(&["2004", "6", "24", "16", "24", "00"]);
    let written_on = with_zone(pacific(), written_on(&cx, pairs)).await;
    check("L244", &written_on.unwrap());
    // `assert_not_respond_to written_on, :time_zone`
    unchecked(
        "L245",
        &["refute_respond_to"],
        "a `NaiveDateTime` has no time zone to ask for: the call does not compile",
    );
}

#[tokio::test]
async fn multiparameter_attributes__test_multiparameter_attributes_on_time_only_column_with_time_zone_aware_attributes_does_not_do_time_zone_conversion(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    with_zone(pacific(), async {
        let pairs = vec![
            ("bonus_time(1i)", "2000"),
            ("bonus_time(2i)", "1"),
            ("bonus_time(3i)", "1"),
            ("bonus_time(4i)", "16"),
            ("bonus_time(5i)", "24"),
        ];
        let topic = AwareTopic::find(1).on(&tx).await.unwrap();
        let topic = topic
            .change()
            .assign_parts(AwareTopic::bonus_time, pairs)
            .unwrap();
        let bonus_time = topic.attribute(AwareTopic::bonus_time).unwrap().0;
        check("L261", &bonus_time.utc());
        check("L262", &(bonus_time.time_zone() != TimeZone::utc()));

        let pairs = written(&["2000", "", "", "", ""]);
        let topic = topic.assign_parts(AwareTopic::written_on, pairs).unwrap();
        check(
            "L269",
            &topic.attribute(AwareTopic::written_on).map(|t| t.0.utc()),
        );
    })
    .await;
}

#[tokio::test]
async fn multiparameter_attributes__test_multiparameter_attributes_setting_time_attribute() {
    let _cx = Cx::new(FIXTURES).await;
    let pairs = vec![("bonus_time(4i)", "01"), ("bonus_time(5i)", "05")];
    let topic = Topic::new().assign_parts(Topic::bonus_time, pairs).unwrap();
    let bonus_time = topic.attribute(Topic::bonus_time).unwrap();
    check("L277", &bonus_time.hour());
    check("L278", &bonus_time.minute());
}

#[tokio::test]
async fn multiparameter_attributes__test_multiparameter_attributes_on_time_with_empty_seconds() {
    let cx = local().await;
    let written_on = written_on_local(&cx, written(&["2004", "6", "24", "16", "24", ""])).await;
    check("L289", &written_on);
}

#[tokio::test]
async fn multiparameter_attributes__test_multiparameter_attributes_setting_date_attribute() {
    let _cx = Cx::new(FIXTURES).await;
    let pairs = written(&["1952", "3", "11"]);
    let topic = Topic::new().assign_parts(Topic::written_on, pairs).unwrap();
    let written_on = topic.attribute(Topic::written_on).unwrap();
    check("L295", &written_on.year());
    check("L296", &written_on.month());
    check("L297", &written_on.day());
}

#[tokio::test]
async fn multiparameter_attributes__test_create_with_multiparameter_attributes_setting_date_attribute(
) {
    let _cx = Cx::new(FIXTURES).await;
    let pairs = written(&["1952", "3", "11"]);
    let values = Topic::new().assign_parts(Topic::written_on, pairs).unwrap();
    let topic = Topic::query().create_with(values).build(Topic::new());
    let written_on = topic.get(Topic::written_on).unwrap();
    check("L302", &written_on.year());
    check("L303", &written_on.month());
    check("L304", &written_on.day());
}

#[tokio::test]
async fn multiparameter_attributes__test_multiparameter_attributes_setting_date_and_time_attribute()
{
    let _cx = Cx::new(FIXTURES).await;
    let pairs = written(&["1952", "3", "11", "13", "55"]);
    let topic = Topic::new().assign_parts(Topic::written_on, pairs).unwrap();
    let written_on = topic.attribute(Topic::written_on).unwrap();
    check("L314", &written_on.year());
    check("L315", &written_on.month());
    check("L316", &written_on.day());
    check("L317", &written_on.hour());
    check("L318", &written_on.minute());
}

#[tokio::test]
async fn multiparameter_attributes__test_create_with_multiparameter_attributes_setting_date_and_time_attribute(
) {
    let _cx = Cx::new(FIXTURES).await;
    let pairs = written(&["1952", "3", "11", "13", "55"]);
    let values = Topic::new().assign_parts(Topic::written_on, pairs).unwrap();
    let topic = Topic::query().create_with(values).build(Topic::new());
    let written_on = topic.get(Topic::written_on).unwrap();
    check("L328", &written_on.year());
    check("L329", &written_on.month());
    check("L330", &written_on.day());
    check("L331", &written_on.hour());
    check("L332", &written_on.minute());
}

#[tokio::test]
async fn multiparameter_attributes__test_multiparameter_attributes_setting_time_but_not_date_on_date_field(
) {
    let _cx = Cx::new(FIXTURES).await;
    let topic = new_topic(written_time(&["13", "55"]));
    check_err("L336", &topic);
}

#[tokio::test]
async fn multiparameter_attributes__test_multiparameter_assignment_of_aggregation() {
    let cx = Cx::new(FIXTURES).await;
    let pairs = vec![
        ("address(1)", "The Street"),
        ("address(2)", "The City"),
        ("address(3)", "The Country"),
    ];
    let address = customer_address(&cx, pairs).await;
    check("L346", &address.unwrap());
}

#[tokio::test]
async fn multiparameter_attributes__test_multiparameter_assignment_of_aggregation_out_of_order() {
    let cx = Cx::new(FIXTURES).await;
    let pairs = vec![
        ("address(3)", "The Country"),
        ("address(2)", "The City"),
        ("address(1)", "The Street"),
    ];
    let address = customer_address(&cx, pairs).await;
    check("L354", &address.unwrap());
}

#[tokio::test]
async fn multiparameter_attributes__test_multiparameter_assignment_of_aggregation_with_missing_values(
) {
    let cx = Cx::new(FIXTURES).await;
    let pairs = vec![("address(2)", "The City"), ("address(3)", "The Country")];
    let address = customer_address(&cx, pairs).await;
    check_err("L358", &address);
    check("L364", &first_attribute(&address));
}

#[tokio::test]
async fn multiparameter_attributes__test_multiparameter_assignment_of_aggregation_with_blank_values(
) {
    let cx = Cx::new(FIXTURES).await;
    let pairs = vec![
        ("address(1)", ""),
        ("address(2)", "The City"),
        ("address(3)", "The Country"),
    ];
    let address = customer_address(&cx, pairs).await;
    check("L372", &address.unwrap());
}

#[tokio::test]
async fn multiparameter_attributes__test_multiparameter_assignment_of_aggregation_with_large_index()
{
    let cx = Cx::new(FIXTURES).await;
    let pairs = vec![
        ("address(1)", "The Street"),
        ("address(2)", "The City"),
        ("address(3000)", "The Country"),
    ];
    let address = customer_address(&cx, pairs).await;
    check_err("L376", &address);
    check("L383", &first_attribute(&address));
}

#[tokio::test]
async fn multiparameter_attributes__test_multiparameter_assigned_attributes_did_not_come_from_user()
{
    let _cx = Cx::new(FIXTURES).await;
    let pairs = written(&["1952", "3", "11", "13", "55"]);
    let topic = Topic::new().assign_parts(Topic::written_on, pairs).unwrap();
    check("L394", &!topic.came_from_user(Topic::written_on));
}

// ---- rows of other files that assign multiparameter attributes (base_test, type/time_test) ----

/// `Topic.new("written_on(4i)" => "16", ..)`: no date part, so one error on `written_on`.
#[tokio::test]
async fn base__test_initialize_with_invalid_attribute() {
    let _cx = Cx::new(FIXTURES).await;
    let topic = new_topic(written_time(&["16", "24", "00"]));
    check_err("L362", &topic);
    let errors = match &topic {
        Err(loco_orm::Error::MultiparameterAssignment(errors)) => errors.0.len(),
        _ => 0,
    };
    check("L367", &errors);
    check("L368", &first_attribute(&topic));
}

/// `with_timezone_config default: :utc`: `Topic.new("bonus_time(1i)" => "2000", ..)`.
#[tokio::test]
async fn base__test_utc_as_time_zone_and_new() {
    let _cx = Cx::new(FIXTURES).await;
    let pairs = vec![
        ("bonus_time(1i)", "2000"),
        ("bonus_time(2i)", "1"),
        ("bonus_time(3i)", "1"),
        ("bonus_time(4i)", "10"),
        ("bonus_time(5i)", "35"),
        ("bonus_time(6i)", "50"),
    ];
    let topic = Topic::new().assign_parts(Topic::bonus_time, pairs).unwrap();
    check("L563", &topic.attribute(Topic::bonus_time));
}

/// `Topic.new(bonus_time: { 4 => 10, 5 => 30 })`: the date of a `time` column is 2000-01-01, before and after a save and a
/// reload. The hash with the positions as keys is written as the pairs of a form.
#[tokio::test]
async fn type__time__test_default_year_is_correct() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let instance_of_time = |key: &str| {
        unchecked(
            key,
            &["assert_instance_of"],
            "the class of the value is the type of the column, `Time`, which the compiler checks",
        );
    };
    let pairs = vec![("bonus_time(4i)", "10"), ("bonus_time(5i)", "30")];
    let topic = Topic::new().assign_parts(Topic::bonus_time, pairs).unwrap();
    check("L13", &topic.attribute(Topic::bonus_time));
    instance_of_time("L14");
    let topic = topic.create().on(&tx).await.unwrap();
    check("L18", &topic.bonus_time);
    instance_of_time("L19");
    let topic = topic.reload().on(&tx).await.unwrap();
    check("L23", &topic.bonus_time);
    instance_of_time("L24");
}
