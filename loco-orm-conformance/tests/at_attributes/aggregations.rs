//! `aggregations_test.rb`. `composed_of` is `impl Composed<Customer> for Value` (D162): the value
//! objects below are the ones of `test/models/customer.rb`; `customers(:david).address` is
//! `Address::compose(&row)`. The fixture lookup is a statement of the recorded window, so these
//! rows check values.
use loco_orm::{AggregateInfo, Composed, ComposedNil, ComposedWrite, Convert, ConvertNil, Part};
use loco_orm_conformance::ar::assoc::q3::{Address, Customer, GpsLocation, Money};
use loco_orm_conformance::oracle::check_held;
use loco_orm_conformance::prelude::*;

const FIXTURES: &[&str] = &["customers"];
const DAVID: i64 = 1;
const ZAPHOD: i64 = 2;
const BARNEY: i64 = 3;

async fn customer(tx: &Transaction<'_>, id: i64) -> Customer {
    Customer::find(Id::new(id)).on(tx).await.expect("customer")
}

/// `Money#exchange_to`: `EXCHANGE_RATES = { "USD_TO_DKK" => 6 }` (`customer.rb`).
fn exchange_to(money: &Money, currency: &str) -> i32 {
    match currency {
        "DKK" => money.amount * 6,
        _ => money.amount,
    }
}

/// `Address#close_to?`: the same city and country (`customer.rb`).
fn close_to(a: &Address, b: &Address) -> bool {
    a.city == b.city && a.country == b.country
}

/// A `GpsLocation` as recorded: its class and what its `==` compares.
fn gps_value(g: &GpsLocation) -> serde_json::Value {
    serde_json::json!({ "__object": "GpsLocation", "ivars": { "@gps_location": g.gps_location } })
}

/// `GpsLocation#latitude` / `#longitude`: the two halves of `"35.5x-105.9"`.
fn latitude(g: &GpsLocation) -> String {
    g.gps_location
        .split('x')
        .next()
        .unwrap_or_default()
        .to_owned()
}
fn longitude(g: &GpsLocation) -> String {
    g.gps_location
        .split('x')
        .nth(1)
        .unwrap_or_default()
        .to_owned()
}

/// `Address` with `allow_nil: true`: nil only when every mapped column is nil (the shared
/// `Address` keeps each part non-nil), so a part may be nil on its own.
struct NilAddress {
    street: Option<String>,
}

impl Composed<Customer> for NilAddress {
    #[allow(
        clippy::option_if_let_else,
        reason = "the match mirrors the two Rails branches it ports"
    )]
    fn matches(&self) -> Cond<Customer> {
        match self.street.clone() {
            Some(street) => Customer::address_street.eq(street),
            None => Customer::address_street.is_null(),
        }
    }
    fn blank() -> Cond<Customer> {
        Customer::address_street.is_null()
    }
    fn compose(row: &Customer) -> Option<Self> {
        if row.address_street.is_none()
            && row.address_city.is_none()
            && row.address_country.is_none()
        {
            return None;
        }
        Some(Self {
            street: row.address_street.clone(),
        })
    }
    fn aggregate() -> AggregateInfo {
        AggregateInfo::new::<Customer, Self>("address").allow_nil()
    }
}

impl Ser for NilAddress {
    fn ser(&self) -> serde_json::Value {
        serde_json::json!({ "__class": "Address" })
    }
}

/// `Fullname` (`customer.rb`): `composed_of :fullname, mapping: %w(name to_s), constructor: Fullname.parse`.
struct Fullname {
    first: String,
    last: String,
}

impl Fullname {
    fn to_s(&self) -> String {
        format!("{} {}", self.first, self.last.to_uppercase())
    }
}

impl Composed<Customer> for Fullname {
    fn matches(&self) -> Cond<Customer> {
        Customer::name.eq(format!("{} {}", self.first, self.last))
    }
    fn blank() -> Cond<Customer> {
        Customer::name.is_null()
    }
    fn compose(row: &Customer) -> Option<Self> {
        let name = row.name.clone()?;
        let mut parts = name.split(' ');
        Some(Self {
            first: parts.next().unwrap_or_default().to_owned(),
            last: parts.next().unwrap_or_default().to_owned(),
        })
    }
    fn aggregate() -> AggregateInfo {
        AggregateInfo::new::<Customer, Self>("fullname").map(Customer::name, "to_s")
    }
}

impl Ser for Fullname {
    fn ser(&self) -> serde_json::Value {
        serde_json::json!({ "__class": "Fullname" })
    }
}

/// `composed_of :address_hash_mapping, class_name: "Address", mapping: { address_street: :street, .. }`.
struct HashAddress {
    street: String,
    city: String,
    country: String,
}

impl Composed<Customer> for HashAddress {
    fn matches(&self) -> Cond<Customer> {
        Cond::all_of([
            Customer::address_street.eq(self.street.clone()),
            Customer::address_city.eq(self.city.clone()),
            Customer::address_country.eq(self.country.clone()),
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
        Some(Self {
            street: row.address_street.clone()?,
            city: row.address_city.clone()?,
            country: row.address_country.clone()?,
        })
    }
    fn aggregate() -> AggregateInfo {
        AggregateInfo::new::<Customer, Self>("address_hash_mapping")
            .map(Customer::address_street, "street")
            .map(Customer::address_city, "city")
            .map(Customer::address_country, "country")
    }
}

#[tokio::test]
async fn aggregations__test_find_single_value_object() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let balance = Money::compose(&customer(&tx, DAVID).await).expect("balance");
    check("L10", &balance.amount);
    check("L11", &balance);
    check("L12", &exchange_to(&balance, "DKK"));
}

#[tokio::test]
async fn aggregations__test_find_multiple_value_object() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let david = customer(&tx, DAVID).await;
    let address = Address::compose(&david).expect("address");
    check("L16", &address.street);
    let different = Address {
        street: "Different Street".into(),
        city: david.address_city.clone().expect("city"),
        country: david.address_country.expect("country"),
    };
    check("L17", &close_to(&address, &different));
}

#[tokio::test]
async fn aggregations__test_reloaded_instance_refreshes_aggregations() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let david = customer(&tx, DAVID).await;
    let gps = GpsLocation::compose(&david).expect("gps");
    check("L53", &latitude(&gps));
    check("L54", &longitude(&gps));
    Customer::query()
        .all_rows()
        .change()
        .set(Customer::gps_location, Some("24x113".to_owned()))
        .update_all()
        .on(&tx)
        .await
        .expect("update_all");
    let david = david.reload().on(&tx).await.expect("reload");
    check("L58", &david.gps_location);
    check("L60", &GpsLocation::compose(&david).map(|g| gps_value(&g)));
}

#[tokio::test]
async fn aggregations__test_allow_nil_gps_is_nil() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    check("L72", &GpsLocation::compose(&customer(&tx, ZAPHOD).await));
}

#[tokio::test]
async fn aggregations__test_allow_nil_address_loaded_when_only_some_attributes_are_nil() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let zaphod = customer(&tx, ZAPHOD).await;
    zaphod
        .clone()
        .change()
        .set(Customer::address_street, None)
        .update()
        .on(&tx)
        .await
        .expect("update");
    let zaphod = zaphod.reload().on(&tx).await.expect("reload");
    let address = NilAddress::compose(&zaphod);
    check("L104", &address);
    check("L105", &address.and_then(|a| a.street));
}

#[tokio::test]
async fn aggregations__test_custom_constructor() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let fullname = Fullname::compose(&customer(&tx, BARNEY).await).expect("fullname");
    check("L136", &fullname.to_s());
    check("L137", &fullname);
}

#[tokio::test]
async fn aggregations__test_hash_mapping() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let address = HashAddress::compose(&customer(&tx, BARNEY).await).expect("address");
    check("L157", &address.street);
    check("L158", &address.city);
    check("L159", &address.country);
}

/// `OverridingAggregationsTest`: `DifferentPerson`'s `composed_of :composed_of` names another
/// class and mapping than `Person`'s; the reflection is not inherited.
struct PersonValue;
struct DifferentName;

/// `Person`, `composed_of :composed_of, mapping: %w(person_first_name first_name)`.
#[model(table_name = "people")]
pub struct Person {
    pub id: Id<Person>,
    pub person_first_name: Option<String>,
}

/// `DifferentPerson`, `mapping: %w(different_person_first_name first_name)`.
#[model(table_name = "people")]
pub struct DifferentPerson {
    pub id: Id<DifferentPerson>,
    pub different_person_first_name: Option<String>,
}

macro_rules! reflected {
    ($model:ident, $t:ty, $col:ident) => {
        impl Composed<$model> for $t {
            fn matches(&self) -> Cond<$model> {
                $model::$col.is_null()
            }
            fn blank() -> Cond<$model> {
                $model::$col.is_null()
            }
            fn compose(_: &$model) -> Option<Self> {
                None
            }
            fn aggregate() -> AggregateInfo {
                AggregateInfo::new::<$model, Self>("composed_of").map($model::$col, "first_name")
            }
        }
    };
}
reflected!(Person, PersonValue, person_first_name);
reflected!(DifferentPerson, DifferentName, different_person_first_name);

#[tokio::test]
async fn aggregations__test_composed_of_aggregation_redefinition_reflections_should_differ_and_not_inherited(
) {
    // `assert_not_equal Person.reflect_on_aggregation(:composed_of), DifferentPerson....`
    let _cx = Cx::new(FIXTURES).await;
    let person = loco_orm::aggregate_of::<Person, PersonValue>();
    let different = loco_orm::aggregate_of::<DifferentPerson, DifferentName>();
    // They have one name; the class and the column differ.
    check_held(
        "L183",
        &["refute_equal"],
        person != different
            && person.name == different.name
            && person.class != different.class
            && person.mapping != different.mapping,
    );
    // The recorded side is the second one's class.
    check("L183#0", &different.class);
}

// ---- assignment through the aggregate (`composed_of` writers; D256, composed-assign) --------

impl ComposedWrite<Customer> for NilAddress {
    #[allow(
        clippy::option_if_let_else,
        reason = "the match mirrors the two Rails branches it ports"
    )]
    fn decompose(&self) -> Vec<Part<Customer>> {
        vec![match self.street.clone() {
            Some(street) => Part::new(Customer::address_street, street),
            None => Part::null(Customer::address_street),
        }]
    }
}

impl ComposedWrite<Customer> for Fullname {
    fn decompose(&self) -> Vec<Part<Customer>> {
        vec![Part::new(Customer::name, self.to_s())]
    }
}

/// `converter: Proc.new { |value| Fullname.parse(value) }` over a string.
impl Convert<Customer, &str> for Fullname {
    fn convert(input: &str) -> Self {
        let (first, last) = input.split_once(' ').unwrap_or((input, ""));
        Self {
            first: first.to_owned(),
            last: last.to_owned(),
        }
    }
}

/// The same converter over the Ruby hash `{ first:, last: }`.
struct NameParts {
    first: &'static str,
    last: &'static str,
}

impl Convert<Customer, NameParts> for Fullname {
    fn convert(input: NameParts) -> Self {
        Self {
            first: input.first.to_owned(),
            last: input.last.to_owned(),
        }
    }
}

impl ComposedWrite<Customer> for HashAddress {
    fn decompose(&self) -> Vec<Part<Customer>> {
        vec![
            Part::new(Customer::address_street, self.street.clone()),
            Part::new(Customer::address_city, self.city.clone()),
            Part::new(Customer::address_country, self.country.clone()),
        ]
    }
}

/// `composed_of :non_blank_gps_location, class_name: "GpsLocation", allow_nil: true,
/// mapping: %w(gps_location gps_location), converter: ..` (a blank string is nil).
struct NonBlankGps {
    gps_location: String,
}

std::thread_local! {
    /// `Customer.gps_conversion_was_run`. `#[tokio::test]` runs each test on its own thread, so
    /// the flag is per test and tests do not share it.
    static GPS_CONVERSION_WAS_RUN: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

impl Composed<Customer> for NonBlankGps {
    fn matches(&self) -> Cond<Customer> {
        Customer::gps_location.eq(self.gps_location.clone())
    }
    fn blank() -> Cond<Customer> {
        Customer::gps_location.is_null()
    }
    fn compose(row: &Customer) -> Option<Self> {
        row.gps_location
            .clone()
            .map(|gps_location| Self { gps_location })
    }
    fn aggregate() -> AggregateInfo {
        AggregateInfo::new::<Customer, Self>("non_blank_gps_location")
            .map(Customer::gps_location, "gps_location")
            .allow_nil()
    }
}

impl ComposedWrite<Customer> for NonBlankGps {
    fn decompose(&self) -> Vec<Part<Customer>> {
        vec![Part::new(Customer::gps_location, self.gps_location.clone())]
    }
}

impl ComposedNil<Customer> for NonBlankGps {
    fn nil() -> Vec<Part<Customer>> {
        vec![Part::null(Customer::gps_location)]
    }
}

impl ConvertNil<Customer, &str> for NonBlankGps {
    fn convert(input: &str) -> Option<Self> {
        GPS_CONVERSION_WAS_RUN.set(true);
        (!input.is_empty()).then(|| Self {
            gps_location: input.to_owned(),
        })
    }
}

#[tokio::test]
async fn aggregations__test_change_single_value_object() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let david = customer(&tx, DAVID).await;
    david
        .change()
        .compose(&Money { amount: 100 })
        .update()
        .on(&tx)
        .await
        .expect("save");
    let balance = Money::compose(&customer(&tx, DAVID).await).expect("balance");
    check("L25", &balance.amount);
}

/// Whether changing the balance read from `row` leaves the row, and what it composes, as they were.
fn balance_is_apart(row: &Customer, amount: i32) -> bool {
    let mut balance = Money::compose(row).expect("balance");
    balance.amount = 20;
    balance.amount != amount
        && row.balance == Some(amount)
        && Money::compose(row) == Some(Money { amount })
}

#[tokio::test]
async fn aggregations__test_immutable_value_objects() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `balance.instance_eval { @amount = 20 }` raises FrozenError. Rust has no frozen value: the balance is a
    // copy that its owner can change, and no error is checked. What is checked is that the customer keeps its own.
    let david = customer(&tx, DAVID).await;
    check_held("L29", &["assert_raises"], balance_is_apart(&david, 50));
    let david = david
        .change()
        .compose(&Money { amount: 100 })
        .update()
        .on(&tx)
        .await
        .expect("update");
    check_held("L32", &["assert_raises"], balance_is_apart(&david, 100));
}

#[tokio::test]
async fn aggregations__test_inferred_mapping() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let david = customer(&tx, DAVID).await;
    let gps = GpsLocation::compose(&david).expect("gps");
    check("L36", &latitude(&gps));
    check("L37", &longitude(&gps));
    let change = david.change().compose(&GpsLocation {
        gps_location: "39x-110".to_owned(),
    });
    let assigned = change.composed::<GpsLocation>().expect("assigned");
    check("L41", &latitude(&assigned));
    check("L42", &longitude(&assigned));
    change.update().on(&tx).await.expect("save");
    let gps = GpsLocation::compose(&customer(&tx, DAVID).await).expect("gps");
    check("L48", &latitude(&gps));
    check("L49", &longitude(&gps));
}

#[tokio::test]
async fn aggregations__test_allow_nil_gps_set_to_nil() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    customer(&tx, DAVID)
        .await
        .change()
        .compose_none::<GpsLocation>()
        .update()
        .on(&tx)
        .await
        .expect("save");
    check("L79", &GpsLocation::compose(&customer(&tx, DAVID).await));
}

#[tokio::test]
async fn aggregations__test_allow_nil_set_address_attributes_to_nil() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let change = customer(&tx, ZAPHOD)
        .await
        .change()
        .compose_none::<Address>();
    check("L84", &change.attribute(Customer::address_street));
    check("L85", &change.attribute(Customer::address_city));
    check("L86", &change.attribute(Customer::address_country));
}

#[tokio::test]
async fn aggregations__test_allow_nil_address_set_to_nil() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    customer(&tx, ZAPHOD)
        .await
        .change()
        .compose_none::<Address>()
        .update()
        .on(&tx)
        .await
        .expect("save");
    check("L93", &Address::compose(&customer(&tx, ZAPHOD).await));
}

#[tokio::test]
async fn aggregations__test_nil_assignment_results_in_nil() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let change = customer(&tx, DAVID).await.change().compose(&GpsLocation {
        gps_location: "39x111".to_owned(),
    });
    let assigned = change.composed::<GpsLocation>();
    check("L110", &assigned.as_ref().map(gps_value));
    let change = change.compose_none::<GpsLocation>();
    check("L112", &change.composed::<GpsLocation>());
}

#[tokio::test]
async fn aggregations__test_nil_return_from_converter_is_respected_when_allow_nil_is_true() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    customer(&tx, DAVID)
        .await
        .change()
        .compose_from_nil::<NonBlankGps, _>("")
        .update()
        .on(&tx)
        .await
        .expect("save");
    check(
        "L119",
        &NonBlankGps::compose(&customer(&tx, DAVID).await).map(|g| g.gps_location),
    );
}

#[tokio::test]
async fn aggregations__test_do_not_run_the_converter_when_nil_was_set() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    GPS_CONVERSION_WAS_RUN.set(false);
    let _ = customer(&tx, DAVID)
        .await
        .change()
        .compose_none::<NonBlankGps>();
    check("L132", &GPS_CONVERSION_WAS_RUN.get().then_some(true));
}

#[tokio::test]
async fn aggregations__test_custom_converter() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let change = customer(&tx, BARNEY)
        .await
        .change()
        .compose_from::<Fullname, _>("Barnoit Gumbleau");
    let fullname = change.composed::<Fullname>().expect("fullname");
    check("L142", &fullname.to_s());
    check("L143", &fullname);
}

#[tokio::test]
async fn aggregations__test_assigning_hash_to_custom_converter() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let change = customer(&tx, BARNEY)
        .await
        .change()
        .compose_from::<Fullname, _>(NameParts {
            first: "Barney",
            last: "Stinson",
        });
    check("L148", &change.attribute(Customer::name));
}

#[tokio::test]
async fn aggregations__test_value_object_with_hash_mapping_assignment_changes_model_attributes() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let barney = customer(&tx, BARNEY).await;
    let address = HashAddress {
        street: "Lively Street".to_owned(),
        city: barney.address_city.clone().expect("city"),
        country: barney.address_country.clone().expect("country"),
    };
    barney
        .change()
        .compose(&address)
        .update()
        .on(&tx)
        .await
        .expect("save");
    check("L167", &customer(&tx, BARNEY).await.address_street);
}
