//! `serializers/json_serialization_test.rb`.
//!
//! The root is asked for per call (`include_root`), so the tests that set Rails'
//! `include_root_in_json` and the ones that pass `root: true` are written alike.

use loco_orm::error::ValidationErrors;
use loco_orm::serializable::from_json;
use loco_orm::{Serializable, Spec};
use loco_orm_conformance::oracle::check_held;
use loco_orm_conformance::prelude::*;
use serde_json::{json, Value};

fn first_id() -> Id<Contact> {
    Id::new(1)
}

/// Rails' `Contact`. `id` and `resident` of its address join the two.
#[derive(serde::Serialize, serde::Deserialize)]
#[model(table_name = "contacts")]
#[has_one(address: Address, foreign_key = resident)]
pub struct Contact {
    #[serde(skip, default = "first_id")]
    pub id: Id<Contact>,
    pub name: Option<String>,
    pub age: Option<i32>,
    #[serde(serialize_with = "loco_orm::serializable::timestamp_opt")]
    pub created_at: Option<Timestamp>,
    pub awesome: Option<bool>,
    pub preferences: Option<Json<Value>>,
}

#[derive(serde::Serialize, serde::Deserialize)]
#[model(primary_key = none)]
pub struct Address {
    pub address_line: Option<String>,
    pub city: Option<String>,
    pub state: Option<String>,
    pub country: Option<String>,
    #[serde(skip)]
    pub resident: Option<Id<Contact>>,
}

/// A contact with its address loaded.
#[derive(serde::Serialize)]
struct Loaded {
    #[serde(flatten)]
    contact: Contact,
    address: Address,
}

/// Rails' `setup`, the address apart.
fn contact() -> Contact {
    Contact {
        id: first_id(),
        name: Some("Konata Izumi".into()),
        age: Some(16),
        created_at: Some("2006-08-01T00:00:00Z".parse().unwrap()),
        awesome: Some(true),
        preferences: Some(Json(json!({ "shows": "anime" }))),
    }
}

fn address() -> Address {
    Address {
        address_line: Some("Cantonment Road".into()),
        city: Some("Trichy".into()),
        state: Some("Tamil Nadu".into()),
        country: Some("India".into()),
        resident: None,
    }
}

fn loaded() -> Loaded {
    Loaded {
        contact: contact(),
        address: address(),
    }
}

const NAME: &str = r#""name":"Konata Izumi""#;
const AGE: &str = r#""age":16"#;
const CREATED_AT: &str = r#""created_at":"2006-08-01T00:00:00.000Z""#;
const AWESOME: &str = r#""awesome":true"#;
const PREFERENCES: &str = r#""preferences":\{"shows":"anime"\}"#;
const ROOT: &str = r#"^\{"contact":\{"#;

/// The five attributes in the text, one key of the trace each; Rails' own regexps.
fn check_attributes(keys: [&str; 5], text: &str) {
    for (key, pattern) in keys
        .into_iter()
        .zip([NAME, AGE, CREATED_AT, AWESOME, PREFERENCES])
    {
        check_match(key, text, pattern);
    }
}

/// `assert_kind_of Hash, value`.
fn check_hash(key: &str, value: &Value) {
    let class = if value.is_object() { "Hash" } else { "other" };
    check(key, &json!({ "__class": class }));
}

/// `%w(name age created_at awesome preferences).each`, a loop over one asserting line.
fn check_fields(key: &str, json: &Value) {
    for field in ["name", "age", "created_at", "awesome", "preferences"] {
        check(key, &json[field]);
    }
}

#[tokio::test]
async fn am__serializers__json_serialization__test_should_not_include_root_in_json_class_method() {
    let _cx = Cx::active_model().await;
    let contact = contact();
    let text = Serializable::new(&contact).to_json().unwrap();
    check_match("L22", &text, ROOT);
    check_attributes(["L23", "L24", "L25", "L26", "L27"], &text);
}

#[tokio::test]
async fn am__serializers__json_serialization__test_should_include_root_in_json_if_include_root_in_json_is_true(
) {
    // The root is asked for on each call: there is no setting of the class.
    let _cx = Cx::active_model().await;
    let contact = contact();
    let text = Serializable::new(&contact)
        .include_root()
        .to_json()
        .unwrap();
    check_match("L35", &text, ROOT);
    check_attributes(["L36", "L37", "L38", "L39", "L40"], &text);
}

#[tokio::test]
async fn am__serializers__json_serialization__test_should_include_root_in_json_option_even_if_the_default_is_set_to_false(
) {
    let _cx = Cx::active_model().await;
    let contact = contact();
    let text = Serializable::new(&contact)
        .include_root()
        .to_json()
        .unwrap();
    check_match("L48", &text, ROOT);
}

#[tokio::test]
async fn am__serializers__json_serialization__test_should_not_include_root_in_json_option() {
    let _cx = Cx::active_model().await;
    let contact = contact();
    let text = Serializable::new(&contact).to_json().unwrap();
    check_match("L54", &text, ROOT);
}

#[tokio::test]
async fn am__serializers__json_serialization__test_should_include_custom_root_in_json() {
    let _cx = Cx::active_model().await;
    let contact = contact();
    let text = Serializable::new(&contact)
        .root("json_contact")
        .to_json()
        .unwrap();
    check_match("L60", &text, r#"^\{"json_contact":\{"#);
    check_attributes(["L61", "L62", "L63", "L64", "L65"], &text);
}

#[tokio::test]
async fn am__serializers__json_serialization__test_should_encode_all_encodable_attributes() {
    let _cx = Cx::active_model().await;
    let contact = contact();
    let text = Serializable::new(&contact).to_json().unwrap();
    check_attributes(["L71", "L72", "L73", "L74", "L75"], &text);
}

#[tokio::test]
async fn am__serializers__json_serialization__test_should_allow_attribute_filtering_with_only() {
    let _cx = Cx::active_model().await;
    let contact = contact();
    let text = Serializable::new(&contact)
        .only(Contact::name)
        .only(Contact::age)
        .to_json()
        .unwrap();
    check_match("L81", &text, NAME);
    check_match("L82", &text, AGE);
    check_match("L83", &text, AWESOME);
    check_match("L84", &text, CREATED_AT);
    check_match("L85", &text, PREFERENCES);
}

#[tokio::test]
async fn am__serializers__json_serialization__test_should_allow_attribute_filtering_with_except() {
    let _cx = Cx::active_model().await;
    let contact = contact();
    let text = Serializable::new(&contact)
        .except(Contact::name)
        .except(Contact::age)
        .to_json()
        .unwrap();
    check_match("L91", &text, NAME);
    check_match("L92", &text, AGE);
    check_match("L93", &text, AWESOME);
    check_match("L94", &text, CREATED_AT);
    check_match("L95", &text, PREFERENCES);
}

#[tokio::test]
async fn am__serializers__json_serialization__test_methods_are_called_on_object() {
    let _cx = Cx::active_model().await;
    let contact = contact();
    let one = Serializable::new(&contact)
        .only(Contact::name)
        .computed("label", |_| "Has cheezburger");
    check_match(
        "L104",
        &one.to_json().unwrap(),
        r#""label":"Has cheezburger""#,
    );
    let both = one
        .computed("favorite_quote", |_| "Constraints are liberating")
        .to_json()
        .unwrap();
    check_match("L108", &both, r#""label":"Has cheezburger""#);
    let quote = r#""favorite_quote":"Constraints are liberating""#;
    check_match("L109", &both, quote);
}

#[tokio::test]
async fn am__serializers__json_serialization__test_should_return_hash_for_errors() {
    let _cx = Cx::active_model().await;
    let mut errors = ValidationErrors::new();
    errors.add(Contact::name, "can't be blank");
    errors.add(Contact::name, "is too short (minimum is 2 characters)");
    errors.add(Contact::age, "must be 16 or over");
    check("L121", &serde_json::to_string(&errors).unwrap());
}

/// The options are the `Serializable` itself: used twice, they still leave out the name and nothing else.
#[tokio::test]
async fn am__serializers__json_serialization__test_serializable_hash_should_not_modify_options_passed_in_argument(
) {
    let _cx = Cx::active_model().await;
    let contact = contact();
    let options = Serializable::new(&contact).except(Contact::name);
    let first = options.serializable_hash().unwrap();
    let second = options.serializable_hash().unwrap();
    // `options[:only]` is still nil: every other column is there.
    let others = ["age", "created_at", "awesome", "preferences"];
    check_held(
        "L128",
        &["assert_nil"],
        first == second && others.iter().all(|name| second.contains_key(*name)),
    );
    // `options[:except]` is still `:name`.
    check_held("L129", &["assert_equal"], !second.contains_key("name"));
}

#[tokio::test]
async fn am__serializers__json_serialization__test_as_json_should_serialize_timestamps() {
    let _cx = Cx::active_model().await;
    let contact = contact();
    let json = Serializable::new(&contact).as_json().unwrap();
    check("L133", &json["created_at"]);
}

#[tokio::test]
async fn am__serializers__json_serialization__test_as_json_should_return_a_hash_if_include_root_in_json_is_true(
) {
    // The root is asked for on each call: there is no setting of the class.
    let _cx = Cx::active_model().await;
    let contact = contact();
    let json = Serializable::new(&contact)
        .include_root()
        .as_json()
        .unwrap();
    check_hash("L141", &json);
    check_hash("L142", &json["contact"]);
    check_fields("L144", &json["contact"]);
}

#[tokio::test]
async fn am__serializers__json_serialization__test_as_json_should_work_with_root_option_set_to_true(
) {
    let _cx = Cx::active_model().await;
    let contact = contact();
    let json = Serializable::new(&contact)
        .include_root()
        .as_json()
        .unwrap();
    check_hash("L153", &json);
    check_hash("L154", &json["contact"]);
    check_fields("L156", &json["contact"]);
}

#[tokio::test]
async fn am__serializers__json_serialization__test_as_json_should_work_with_root_option_set_to_string(
) {
    let _cx = Cx::active_model().await;
    let contact = contact();
    let json = Serializable::new(&contact)
        .root("connection")
        .as_json()
        .unwrap();
    check_hash("L163", &json);
    check_hash("L164", &json["connection"]);
    check_fields("L166", &json["connection"]);
}

#[tokio::test]
async fn am__serializers__json_serialization__test_as_json_should_allow_attribute_filtering_with_except(
) {
    let _cx = Cx::active_model().await;
    let contact = contact();
    let json = Serializable::new(&contact)
        .except(Contact::age)
        .except(Contact::created_at)
        .except(Contact::awesome)
        .except(Contact::preferences)
        .as_json()
        .unwrap();
    check_hash("L173", &json);
    check("L174", &json);
}

#[tokio::test]
async fn am__serializers__json_serialization__test_as_json_should_allow_attribute_filtering_with_only(
) {
    let _cx = Cx::active_model().await;
    let contact = contact();
    let json = Serializable::new(&contact)
        .only(Contact::name)
        .as_json()
        .unwrap();
    check_hash("L180", &json);
    check("L181", &json);
}

#[tokio::test]
async fn am__serializers__json_serialization__test_as_json_should_work_with_methods_options() {
    let _cx = Cx::active_model().await;
    let contact = contact();
    let json = Serializable::new(&contact)
        .computed("social", |_| ["twitter", "github"])
        .as_json()
        .unwrap();
    check_hash("L187", &json);
    check_fields("L189", &json);
    check("L189", &json["social"]);
}

#[tokio::test]
async fn am__serializers__json_serialization__test_as_json_should_work_with_include_option() {
    let _cx = Cx::active_model().await;
    let record = loaded();
    let json = Serializable::<_, Contact>::of(&record)
        .include(Contact::address, Spec::new())
        .as_json()
        .unwrap();
    check_hash("L196", &json);
    check_hash("L197", &json["address"]);
    check_fields("L199", &json);
    for field in ["address_line", "city", "state", "country"] {
        check("L202", &json["address"][field]);
    }
}

#[tokio::test]
async fn am__serializers__json_serialization__test_as_json_should_work_with_include_option_paired_with_only_filter(
) {
    let _cx = Cx::active_model().await;
    let record = loaded();
    let json = Serializable::<_, Contact>::of(&record)
        .include(Contact::address, Spec::new().only(Address::city))
        .as_json()
        .unwrap();
    check_hash("L209", &json);
    check_fields("L211", &json);
    check("L213", &json["address"]);
}

#[tokio::test]
async fn am__serializers__json_serialization__test_as_json_should_work_with_include_option_paired_with_except_filter(
) {
    let _cx = Cx::active_model().await;
    let record = loaded();
    let json = Serializable::<_, Contact>::of(&record)
        .include(
            Contact::address,
            Spec::new()
                .except(Address::address_line)
                .except(Address::state)
                .except(Address::country),
        )
        .as_json()
        .unwrap();
    check_hash("L219", &json);
    check_fields("L221", &json);
    check("L223", &json["address"]);
}

#[tokio::test]
async fn am__serializers__json_serialization__test_from_json_should_work_without_a_root_class_attribute(
) {
    let _cx = Cx::active_model().await;
    let contact = contact();
    let text = Serializable::new(&contact).to_json().unwrap();
    let read: Contact = from_json(&text, false).unwrap();
    check("L230", &read.name);
    check("L231", &read.age);
    check("L232", &read.created_at);
    check("L233", &read.awesome);
    check("L234", &read.preferences);
}

#[tokio::test]
async fn am__serializers__json_serialization__test_from_json_should_work_without_a_root_method_parameter(
) {
    let _cx = Cx::active_model().await;
    let contact = contact();
    let text = Serializable::new(&contact).to_json().unwrap();
    let read: Contact = from_json(&text, false).unwrap();
    check("L241", &read.name);
    check("L242", &read.age);
    check("L243", &read.created_at);
    check("L244", &read.awesome);
    check("L245", &read.preferences);
}

#[tokio::test]
async fn am__serializers__json_serialization__test_from_json_should_work_with_a_root_method_parameter(
) {
    let _cx = Cx::active_model().await;
    let contact = contact();
    let text = Serializable::new(&contact).root("true").to_json().unwrap();
    let read: Contact = from_json(&text, true).unwrap();
    check("L252", &read.name);
    check("L253", &read.age);
    check("L254", &read.created_at);
    check("L255", &read.awesome);
    check("L256", &read.preferences);
}

/// A contact that writes its own JSON, as Rails' `as_json` override does.
struct Custom(Contact);

impl serde::Serialize for Custom {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let created_at = Serializable::new(&self.0)
            .as_json()
            .map_err(serde::ser::Error::custom)?["created_at"]
            .take();
        json!({ "name": self.0.name, "created_at": created_at }).serialize(serializer)
    }
}

/// A contact that narrows the options and hands on to the usual JSON, as `super(only: [:name])`.
struct Narrowed(Contact);

impl serde::Serialize for Narrowed {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        Serializable::new(&self.0)
            .only(Contact::name)
            .serialize(serializer)
    }
}

#[tokio::test]
async fn am__serializers__json_serialization__test_custom_as_json_should_be_honored_when_generating_json(
) {
    let _cx = Cx::active_model().await;
    let text = serde_json::to_string(&Custom(contact())).unwrap();
    check_match("L263", &text, NAME);
    check_match("L264", &text, CREATED_AT);
    check_match("L265", &text, r#""awesome":"#);
    check_match("L266", &text, r#""preferences":"#);
}

#[tokio::test]
async fn am__serializers__json_serialization__test_custom_as_json_options_should_be_extensible() {
    let _cx = Cx::active_model().await;
    let text = serde_json::to_string(&Narrowed(contact())).unwrap();
    check_match("L273", &text, NAME);
    check_match("L274", &text, CREATED_AT);
    check_match("L275", &text, r#""awesome":"#);
    check_match("L276", &text, r#""preferences":"#);
}

#[tokio::test]
async fn am__serializers__json_serialization__test_class_model_name_should_be_json_encodable() {
    let _cx = Cx::active_model().await;
    let text = serde_json::to_string(&Contact::model_name()).unwrap();
    check_match("L280", &text, r#""Contact""#);
}
