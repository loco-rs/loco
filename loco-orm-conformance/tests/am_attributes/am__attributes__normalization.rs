//! `attributes/normalization_test.rb`: `#[column(normalize = f)]` on a model without a table.
#![allow(
    clippy::needless_pass_by_value,
    clippy::unnecessary_wraps,
    reason = "the callback or column type gives the signature"
)]
use std::cell::RefCell;

use loco_orm::types::{Attr, AttributeInput, DateTimeAttr, IntegerAttr, NaiveDateTime};
use loco_orm::write::tracked::Tracked;
use loco_orm_conformance::oracle::check_held;
use loco_orm_conformance::prelude::*;

type Integer = Attr<IntegerAttr<i64>>;
type DateTime = Attr<DateTimeAttr<6>>;

/// `name.titlecase` for words of letters.
fn capitalized(name: &str) -> String {
    name.split_whitespace()
        .map(|word| {
            let (first, rest) = word.split_at(1);
            first.to_uppercase() + &rest.to_lowercase()
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// `name.presence&.titlecase`.
fn titlecase(name: String) -> Option<String> {
    (!name.trim().is_empty()).then(|| capitalized(&name))
}

/// `name&.titlecase || "Untitled"`.
fn titlecase_or_untitled(name: Option<String>) -> Option<String> {
    Some(name.map_or_else(|| "Untitled".to_owned(), |name| capitalized(&name)))
}

/// `name.reverse`, on top of what the parent class does. A column has one function, and a type does not
/// take over another's: this one calls it.
fn titlecase_then_reverse(name: String) -> Option<String> {
    NormalizedAircraft::normalize_value_for(NormalizedAircraft::name, name)
        .map(|name| name.chars().rev().collect())
}

/// `name.succ` for one letter or digit.
fn succ(name: String) -> Option<String> {
    name.bytes().map(|b| char::from(b + 1).to_string()).next()
}

/// `time.noon`.
fn noon(time: DateTime) -> Option<DateTime> {
    time.0.date().and_hms_opt(12, 0, 0).map(Attr)
}

thread_local! {
    static VALIDATED_NAME: RefCell<Option<String>> = const { RefCell::new(None) };
}

/// `validate { self.validated_name = name.dup }`.
fn validated_name(name: &str) -> std::result::Result<(), String> {
    VALIDATED_NAME.set(Some(name.to_owned()));
    Ok(())
}

/// `class NormalizedAircraft`.
#[derive(Default)]
#[model(primary_key = none)]
pub struct NormalizedAircraft {
    #[column(normalize = noon)]
    pub manufactured_at: Option<DateTime>,
    #[column(normalize = titlecase)]
    #[validate(custom = validated_name)]
    pub name: Option<String>,
    pub wheels_count: Option<Integer>,
    pub wheels_owned_at: Option<DateTime>,
}

/// `Time.utc(1999, 12, 31, 12, 34, 56)`.
fn time() -> NaiveDateTime {
    "1999-12-31T12:34:56".parse().unwrap()
}

/// `@aircraft`.
fn aircraft() -> Tracked<NormalizedAircraft> {
    let mut aircraft = Tracked::new(NormalizedAircraft {
        wheels_count: Some(Attr(0)),
        ..NormalizedAircraft::default()
    });
    aircraft.set(NormalizedAircraft::name, "fly HIGH");
    aircraft.set(NormalizedAircraft::manufactured_at, Attr(time()));
    aircraft
}

/// `@aircraft.name.downcase!`.
fn downcase(aircraft: &mut NormalizedAircraft) {
    aircraft.name.as_mut().unwrap().make_ascii_lowercase();
}

#[tokio::test]
async fn am__attributes__normalization__test_normalizes_value_from_validation() {
    let _cx = Cx::active_model().await;
    let mut aircraft = aircraft();
    aircraft.validate().unwrap();
    check("L33", &aircraft.name);
}

#[tokio::test]
async fn am__attributes__normalization__test_normalizes_value_from_assignment() {
    let _cx = Cx::active_model().await;
    let mut aircraft = aircraft();
    aircraft.set(NormalizedAircraft::name, "fly HIGHER");
    check("L38", &aircraft.name);
}

#[tokio::test]
async fn am__attributes__normalization__test_normalizes_changed_in_place_value_before_validation() {
    let _cx = Cx::active_model().await;
    let mut aircraft = aircraft();
    downcase(&mut aircraft);
    check("L43", &aircraft.name);
    aircraft.validate().unwrap();
    check("L46", &VALIDATED_NAME.take());
}

#[tokio::test]
async fn am__attributes__normalization__test_normalizes_value_on_demand() {
    let _cx = Cx::active_model().await;
    let mut aircraft = aircraft();
    downcase(&mut aircraft);
    check("L51", &aircraft.name);
    aircraft.normalize_attribute(NormalizedAircraft::name);
    check("L54", &aircraft.name);
}

#[tokio::test]
async fn am__attributes__normalization__test_normalizes_value_without_model() {
    let _cx = Cx::active_model().await;
    check(
        "L58",
        &NormalizedAircraft::normalize_value_for(NormalizedAircraft::name, "titlecase ME"),
    );
}

#[tokio::test]
async fn am__attributes__normalization__test_casts_value_when_no_normalization_is_declared() {
    // `normalize_value_for` takes a value of the column's type, so the port casts "6" before the call.
    let _cx = Cx::active_model().await;
    let input: Option<Integer> = Attr::cast("6").unwrap();
    let count = NormalizedAircraft::normalize_value_for(NormalizedAircraft::wheels_count, input);
    check("L62", &count.map(|count| count.0));
}

#[tokio::test]
async fn am__attributes__normalization__test_casts_value_before_applying_normalization() {
    let _cx = Cx::active_model().await;
    let mut aircraft = aircraft();
    // `@time.to_s`.
    let input: Option<DateTime> = Attr::cast("1999-12-31 12:34:56 UTC").unwrap();
    aircraft.set(NormalizedAircraft::manufactured_at, input);
    check("L67", &aircraft.manufactured_at.as_ref().map(|time| time.0));
}

#[tokio::test]
async fn am__attributes__normalization__test_ignores_nil_by_default() {
    let _cx = Cx::active_model().await;
    check(
        "L71",
        &NormalizedAircraft::normalize_value_for(NormalizedAircraft::name, None),
    );
}

/// `including_nil`.
#[model(primary_key = none)]
pub struct IncludingNil {
    #[column(normalize = titlecase_or_untitled, apply_to_nil)]
    pub name: Option<String>,
}

#[tokio::test]
async fn am__attributes__normalization__test_normalizes_nil_if_apply_to_nil() {
    let _cx = Cx::active_model().await;
    check(
        "L79",
        &IncludingNil::normalize_value_for(IncludingNil::name, None),
    );
}

/// `titlecase_then_reverse`.
#[model(primary_key = none)]
pub struct TitlecaseThenReverse {
    #[column(normalize = titlecase_then_reverse)]
    pub name: Option<String>,
}

#[tokio::test]
async fn am__attributes__normalization__test_can_stack_normalizations() {
    let _cx = Cx::active_model().await;
    let stacked = TitlecaseThenReverse::normalize_value_for(
        TitlecaseThenReverse::name,
        "titlecase THEN reverse",
    );
    check("L87", &stacked);
    let single =
        NormalizedAircraft::normalize_value_for(NormalizedAircraft::name, "ONLY titlecase");
    check("L88", &single);
}

/// `succ` and `count_applied`.
#[derive(Default)]
#[model(primary_key = none)]
pub struct Succ {
    #[column(normalize = succ)]
    pub name: Option<String>,
}

#[tokio::test]
async fn am__attributes__normalization__test_does_not_re_apply_normalization_on_repeated_validation(
) {
    let _cx = Cx::active_model().await;
    let mut aircraft = Tracked::new(Succ::default());
    aircraft.set(Succ::name, "a");
    check("L97", &aircraft.name);
    aircraft.validate().unwrap();
    aircraft.validate().unwrap();
    check("L101", &aircraft.name);
}

#[tokio::test]
async fn am__attributes__normalization__test_minimizes_number_of_times_normalization_is_applied() {
    let _cx = Cx::active_model().await;
    let mut aircraft = Tracked::new(Succ::default());
    aircraft.set(Succ::name, "0");
    check("L110", &aircraft.name);
    aircraft.set(Succ::name, "0");
    // The trace holds the string as the later `replace("0")` left it; the assertion expects "1".
    check_held(
        "L113",
        &["assert_equal"],
        aircraft.name.as_deref() == Some("1"),
    );
    let name = aircraft.name.as_mut().unwrap();
    name.replace_range(.., "0");
    check("L116", &aircraft.name);
}
