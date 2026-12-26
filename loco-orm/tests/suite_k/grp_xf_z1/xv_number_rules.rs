//! `numericality`, `comparison` and `acceptance` as Rails runs them, and the options
//! `validators_on` lists.
#![allow(clippy::unwrap_used)]

use loco_orm::prelude::*;
use loco_orm::validate::{Number, Numeric};
use loco_orm::Build;
use loco_orm::Decimal;

const LIMIT: i32 = 10;

fn least(draft: &Draft<Offer>) -> i64 {
    draft.get(Offer::floor).unwrap_or(1)
}
fn whole(draft: &Draft<Offer>) -> bool {
    draft.get(Offer::floor).is_none()
}

#[model(primary_key = none)]
pub struct Offer {
    pub floor: Option<i64>,
    #[validate(numericality, allow_nil)]
    pub text: Option<String>,
    #[validate(numericality(only_integer), allow_nil)]
    pub whole: Option<String>,
    #[validate(numericality(only_numeric), allow_nil)]
    pub strict: Option<String>,
    #[validate(numericality(odd, less_than = LIMIT, greater_than = -1), allow_nil)]
    pub ordered: Option<String>,
    #[validate(numericality(in_range = 1..=3, message = "is not in %{count}"), allow_nil)]
    pub within: Option<f64>,
    #[validate(numericality(greater_than_or_equal_to = least, only_integer = whole), allow_nil)]
    pub computed: Option<f64>,
    #[validate(numericality(equal_to = 10_000_000_000, other_than = 1.5), allow_nil)]
    pub large: Option<Decimal>,
}

#[test]
fn a_text_is_checked_for_a_number() {
    let on = |build: Build<Offer>| match build.validate() {
        Ok(_) => Vec::new(),
        Err(errors) => errors.full_messages(),
    };
    assert!(on(Offer::new().set(Offer::text, "1_000.5")).is_empty());
    assert_eq!(
        on(Offer::new().set(Offer::text, "12a")),
        ["Text is not a number"]
    );
    assert_eq!(
        on(Offer::new().set(Offer::text, "")),
        ["Text is not a number"]
    );
    assert!(on(Offer::new().set(Offer::whole, "+12")).is_empty());
    assert_eq!(
        on(Offer::new().set(Offer::whole, "12.0")),
        ["Whole must be an integer"]
    );
    assert_eq!(
        on(Offer::new().set(Offer::strict, "12")),
        ["Strict is not a number"]
    );
    // Rails' order: the comparisons, then `odd`.
    assert_eq!(
        on(Offer::new().set(Offer::ordered, "12")),
        ["Ordered must be less than 10", "Ordered must be odd"]
    );
    assert_eq!(
        on(Offer::new().set(Offer::within, 3.5)),
        ["Within is not in 1..3"]
    );
    assert_eq!(
        on(Offer::new().set(Offer::computed, 2.0).set(Offer::floor, 3)),
        ["Computed must be greater than or equal to 3"]
    );
    assert_eq!(
        on(Offer::new().set(Offer::computed, 2.0)),
        ["Computed must be an integer"]
    );
    assert_eq!(
        on(Offer::new().set(Offer::large, Decimal::new(15, 1))),
        [
            "Large must be equal to 10000000000",
            "Large must be other than 1.5"
        ]
    );
}

#[test]
fn details_carry_the_number_compared() {
    let errors = Offer::new()
        .set(Offer::ordered, "012.50")
        .validate()
        .unwrap_err();
    let value = errors.details_valued().next().unwrap().3.cloned();
    assert_eq!(value, Some("12.5".into()));
    let errors = Offer::new()
        .set(Offer::text, "012a")
        .validate()
        .unwrap_err();
    let value = errors.details_valued().next().unwrap().3.cloned();
    assert_eq!(value, Some("012a".into()));
}

/// A type of the application, checked through `Numeric`.
struct Percent(i64);
impl Numeric for Percent {
    fn number(&self) -> Option<Number> {
        Some(self.0.into())
    }
}

#[test]
fn a_type_of_the_application_can_be_a_number() {
    assert!(loco_orm::validate::numericality(Some(&Percent(4))).is_none());
    assert!(loco_orm::validate::numericality::<Percent>(None).is_some());
}

#[model(primary_key = none)]
pub struct Event {
    pub starts_on: Option<chrono::NaiveDate>,
    #[validate(comparison(greater_than = |d| d.get(Event::starts_on).unwrap_or_default()))]
    pub ends_on: Option<chrono::NaiveDate>,
    #[validate(
        comparison(other_than = 17, greater_than = 13, message = "of %{count} fails"),
        allow_nil
    )]
    pub seats: Option<i32>,
    #[validate(comparison(less_than = "m"), allow_blank)]
    pub code: Option<String>,
    #[validate(comparison(less_than_or_equal_to = 2.5), allow_nil)]
    pub price: Option<Decimal>,
}

#[test]
fn a_value_is_compared_with_bounds() {
    let day = |d| chrono::NaiveDate::from_ymd_opt(2020, 8, d).unwrap();
    let event = || {
        Event::new()
            .set(Event::starts_on, day(2))
            .set(Event::ends_on, day(3))
    };
    let on = |build: Build<Event>| match build.validate() {
        Ok(_) => Vec::new(),
        Err(errors) => errors.full_messages(),
    };
    assert!(on(event()).is_empty());
    assert_eq!(
        on(event().set(Event::ends_on, day(1))),
        ["Ends on must be greater than 2020-08-02"]
    );
    assert_eq!(on(Event::new()), ["Ends on can't be blank"]);
    assert_eq!(on(event().set(Event::seats, 12)), ["Seats of 13 fails"]);
    assert_eq!(on(event().set(Event::seats, 17)), ["Seats of 17 fails"]);
    assert!(on(event().set(Event::code, "")).is_empty());
    assert_eq!(
        on(event().set(Event::code, "z")),
        ["Code must be less than m"]
    );
    assert_eq!(
        on(event().set(Event::price, Decimal::new(26, 1))),
        ["Price must be less than or equal to 2.5"]
    );
}

#[model(primary_key = none)]
pub struct Signup {
    #[validate(acceptance)]
    pub terms: Option<bool>,
    #[validate(acceptance(message = "must be ticked"))]
    pub rules: Option<String>,
    #[validate(acceptance(accept = ["yes", "I agree."]))]
    pub eula: Option<String>,
    #[validate(acceptance(accept = 1, allow_nil = false))]
    pub age: Option<i32>,
}

#[test]
fn a_box_is_accepted() {
    let signup = || Signup::new().set(Signup::age, 1);
    let on = |build: Build<Signup>| match build.validate() {
        Ok(_) => Vec::new(),
        Err(errors) => errors.full_messages(),
    };
    assert!(on(signup()).is_empty());
    assert!(on(signup().set(Signup::terms, true).set(Signup::rules, "1")).is_empty());
    assert_eq!(
        on(signup().set(Signup::terms, false)),
        ["Terms must be accepted"]
    );
    assert_eq!(
        on(signup().set(Signup::rules, "")),
        ["Rules must be ticked"]
    );
    assert!(on(signup().set(Signup::eula, "I agree.")).is_empty());
    assert_eq!(
        on(signup().set(Signup::eula, "1")),
        ["Eula must be accepted"]
    );
    assert_eq!(on(Signup::new()), ["Age must be accepted"]);
}

#[test]
fn validators_list_their_options() {
    let on = Offer::validators_on(Offer::within);
    assert_eq!(on[0].rule, "numericality");
    assert_eq!(on[0].option("in_range"), Some("1..=3"));
    assert_eq!(on[0].option("message"), Some("is not in %{count}"));
    assert_eq!(on[0].option("allow_nil"), Some("true"));
    assert_eq!(on[0].option("odd"), None);
    assert_eq!(
        Offer::validators_on(Offer::ordered)[0].options,
        [
            ("odd", "true"),
            ("less_than", "LIMIT"),
            ("greater_than", "-1"),
            ("allow_nil", "true")
        ]
    );
}
