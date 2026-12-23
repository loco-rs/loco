//! `validations/comparison_validation_test.rb`.

use std::cmp::Ordering;

use chrono::{DateTime, FixedOffset, NaiveDate, TimeZone, Utc};
use loco_orm::error::ValidationErrors;
use loco_orm::types::{Attr, AttributeInput, AttributeType};
use loco_orm_conformance::prelude::*;

type Checked = Result<(), ValidationErrors>;

/// Rails adds the rule to `Topic` in the test and clears it afterwards; here each rule is a struct of
/// its own, whose `approved` has the type of the values. `check(value)` is
/// `Topic.new(approved: value).valid?`.
macro_rules! topic {
    ($name:ident: $type:ty, $($rules:tt)*) => {
        #[model(primary_key = none)]
        struct $name {
            title: Option<String>,
            #[validate($($rules)*)]
            approved: Option<$type>,
        }
        impl $name {
            fn check(value: impl Into<Option<$type>>) -> Checked {
                Self::new()
                    .set(Self::title, "comparison test")
                    .set(Self::approved, value.into())
                    .validate()
            }
        }
    };
}

fn approved(t: &Checked) -> Vec<&str> {
    let Err(errors) = t else { return Vec::new() };
    let on = errors.iter().filter(|(name, _)| *name == "approved");
    on.map(|(_, message)| message).collect()
}

/// `assert_invalid_values(values)`.
fn assert_invalid_values<const N: usize>(topics: [Checked; N]) {
    for t in topics {
        check_errors("L317", &t);
        check("L317", &t.is_err());
        check("L318", &!approved(&t).is_empty());
    }
}

/// `assert_invalid_values(values, error)`, which also matches the first message.
fn assert_invalid_values_with_error<const N: usize>(topics: [Checked; N]) {
    for t in topics {
        check_errors("L317", &t);
        check("L317", &t.is_err());
        check("L318", &!approved(&t).is_empty());
        check("L319", &approved(&t).first());
    }
}

/// `assert_valid_values(values)`.
fn assert_valid_values<const N: usize>(topics: [Checked; N]) {
    for t in topics {
        check_errors("L325", &t);
        check("L325", &t.is_ok());
    }
}

/// `Date.new(y, m, d)`.
fn date(y: i32, m: u32, d: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(y, m, d).unwrap()
}

/// `DateTime.new(y, m, d, h, min)`.
fn datetime(y: i32, m: u32, d: u32, h: u32, min: u32) -> DateTime<Utc> {
    Utc.with_ymd_and_hms(y, m, d, h, min, 0).unwrap()
}

/// `Time.at(seconds)` as the value of a column.
fn at(seconds: i64) -> DateTime<Utc> {
    DateTime::from_timestamp(seconds, 0).unwrap()
}

/// `Time.at(seconds)` as a bound, whose message shows the offset.
fn time(seconds: i64) -> DateTime<FixedOffset> {
    DateTime::from_timestamp(seconds, 0).unwrap().fixed_offset()
}

/// The `requested` method the tests define.
fn requested<M: Model>(_topic: &Draft<M>) -> NaiveDate {
    date(2020, 8, 1)
}

/// `Struct.new(:amount) { include Comparable; def <=>(other) = amount % 100 <=> other.amount % 100 }`.
#[derive(Clone, Debug)]
struct Custom {
    amount: i64,
}
impl PartialEq for Custom {
    fn eq(&self, other: &Self) -> bool {
        self.partial_cmp(other) == Some(Ordering::Equal)
    }
}
impl PartialOrd for Custom {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        (self.amount % 100).partial_cmp(&(other.amount % 100))
    }
}
/// Ruby's `Struct#to_s`.
impl std::fmt::Display for Custom {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "#<struct amount={}>", self.amount)
    }
}
/// The attribute type that lets a field hold a `Custom`.
struct CustomType;
impl AttributeType for CustomType {
    type Value = Custom;
    type Db = i64;
    fn cast(input: AttributeInput) -> loco_orm::Result<Option<Custom>> {
        Ok(match input {
            AttributeInput::Int(amount) => Some(Custom { amount }),
            _ => None,
        })
    }
    fn deserialize(amount: i64) -> Custom {
        Custom { amount }
    }
    fn serialize(value: &Custom) -> i64 {
        value.amount
    }
}
fn custom(amount: i64) -> Attr<CustomType> {
    Attr(Custom { amount })
}

topic!(GreaterThanNumeric: i64, comparison(greater_than = 10));

#[tokio::test]
async fn am__validations__comparison_validation__test_validates_comparison_with_greater_than_using_numeric(
) {
    let _cx = Cx::active_model().await;
    assert_invalid_values_with_error([
        GreaterThanNumeric::check(-12),
        GreaterThanNumeric::check(10),
    ]);
    assert_valid_values([GreaterThanNumeric::check(11)]);
}

topic!(GreaterThanDate: NaiveDate, comparison(greater_than = date(2020, 8, 2)));
topic!(GreaterThanDateTime: DateTime<Utc>, comparison(greater_than = date(2020, 8, 2)));

#[tokio::test]
async fn am__validations__comparison_validation__test_validates_comparison_with_greater_than_using_date(
) {
    let _cx = Cx::active_model().await;
    assert_invalid_values_with_error([
        GreaterThanDate::check(date(2019, 8, 3)),
        GreaterThanDate::check(date(2020, 7, 3)),
        GreaterThanDate::check(date(2020, 8, 1)),
        GreaterThanDate::check(date(2020, 8, 2)),
        GreaterThanDateTime::check(datetime(2020, 8, 1, 12, 34)),
    ]);
    assert_valid_values([
        GreaterThanDate::check(date(2020, 8, 3)),
        GreaterThanDateTime::check(datetime(2020, 8, 2, 12, 34)),
    ]);
}

topic!(GreaterThanTime: DateTime<Utc>, comparison(greater_than = time(1596285240)));

#[tokio::test]
async fn am__validations__comparison_validation__test_validates_comparison_with_greater_than_using_time(
) {
    let _cx = Cx::active_model().await;
    assert_invalid_values_with_error([
        GreaterThanTime::check(at(1596285240)),
        GreaterThanTime::check(at(1593714600)),
    ]);
    assert_valid_values([
        GreaterThanTime::check(at(1596371640)),
        GreaterThanTime::check(at(1596393000)),
    ]);
}

topic!(GreaterThanString: String, comparison(greater_than = "cat"));

#[tokio::test]
async fn am__validations__comparison_validation__test_validates_comparison_with_greater_than_using_string(
) {
    let _cx = Cx::active_model().await;
    assert_invalid_values_with_error([
        GreaterThanString::check("ant".to_owned()),
        GreaterThanString::check("cat".to_owned()),
    ]);
    assert_valid_values([
        GreaterThanString::check("dog".to_owned()),
        GreaterThanString::check("whale".to_owned()),
    ]);
}

topic!(GreaterThanOrEqualToNumeric: i64, comparison(greater_than_or_equal_to = 10));

#[tokio::test]
async fn am__validations__comparison_validation__test_validates_comparison_with_greater_than_or_equal_to_using_numeric(
) {
    let _cx = Cx::active_model().await;
    assert_invalid_values_with_error([
        GreaterThanOrEqualToNumeric::check(-12),
        GreaterThanOrEqualToNumeric::check(5),
    ]);
    assert_valid_values([
        GreaterThanOrEqualToNumeric::check(11),
        GreaterThanOrEqualToNumeric::check(10),
    ]);
}

topic!(GreaterThanOrEqualToDate: NaiveDate, comparison(greater_than_or_equal_to = date(2020, 8, 2)));
topic!(GreaterThanOrEqualToDateTime: DateTime<Utc>, comparison(greater_than_or_equal_to = date(2020, 8, 2)));

#[tokio::test]
async fn am__validations__comparison_validation__test_validates_comparison_with_greater_than_or_equal_to_using_date(
) {
    let _cx = Cx::active_model().await;
    assert_invalid_values_with_error([
        GreaterThanOrEqualToDate::check(date(2019, 8, 3)),
        GreaterThanOrEqualToDate::check(date(2020, 7, 3)),
        GreaterThanOrEqualToDate::check(date(2020, 8, 1)),
        GreaterThanOrEqualToDateTime::check(datetime(2020, 8, 1, 12, 34)),
    ]);
    assert_valid_values([
        GreaterThanOrEqualToDate::check(date(2020, 8, 3)),
        GreaterThanOrEqualToDateTime::check(datetime(2020, 8, 2, 12, 34)),
        GreaterThanOrEqualToDate::check(date(2020, 8, 2)),
    ]);
}

topic!(GreaterThanOrEqualToTime: DateTime<Utc>, comparison(greater_than_or_equal_to = time(1596285240)));

#[tokio::test]
async fn am__validations__comparison_validation__test_validates_comparison_with_greater_than_or_equal_to_using_time(
) {
    let _cx = Cx::active_model().await;
    assert_invalid_values_with_error([
        GreaterThanOrEqualToTime::check(at(1564662840)),
        GreaterThanOrEqualToTime::check(at(1596285230)),
    ]);
    assert_valid_values([
        GreaterThanOrEqualToTime::check(at(1596285240)),
        GreaterThanOrEqualToTime::check(at(1596285241)),
    ]);
}

topic!(GreaterThanOrEqualToString: String, comparison(greater_than_or_equal_to = "cat"));

#[tokio::test]
async fn am__validations__comparison_validation__test_validates_comparison_with_greater_than_or_equal_to_using_string(
) {
    let _cx = Cx::active_model().await;
    assert_invalid_values_with_error([GreaterThanOrEqualToString::check("ant".to_owned())]);
    assert_valid_values([
        GreaterThanOrEqualToString::check("cat".to_owned()),
        GreaterThanOrEqualToString::check("dog".to_owned()),
        GreaterThanOrEqualToString::check("whale".to_owned()),
    ]);
}

topic!(EqualToNumeric: i64, comparison(equal_to = 10));

#[tokio::test]
async fn am__validations__comparison_validation__test_validates_comparison_with_equal_to_using_numeric(
) {
    let _cx = Cx::active_model().await;
    assert_invalid_values_with_error([
        EqualToNumeric::check(-12),
        EqualToNumeric::check(5),
        EqualToNumeric::check(11),
    ]);
    assert_valid_values([EqualToNumeric::check(10)]);
}

topic!(EqualToDate: NaiveDate, comparison(equal_to = date(2020, 8, 2)));
topic!(EqualToDateTime: DateTime<Utc>, comparison(equal_to = date(2020, 8, 2)));

#[tokio::test]
async fn am__validations__comparison_validation__test_validates_comparison_with_equal_to_using_date(
) {
    let _cx = Cx::active_model().await;
    assert_invalid_values_with_error([
        EqualToDate::check(date(2019, 8, 3)),
        EqualToDate::check(date(2020, 7, 3)),
        EqualToDate::check(date(2020, 8, 1)),
        EqualToDateTime::check(datetime(2020, 8, 1, 12, 34)),
        EqualToDate::check(date(2020, 8, 3)),
        EqualToDateTime::check(datetime(2020, 8, 2, 12, 34)),
    ]);
    assert_valid_values([
        EqualToDate::check(date(2020, 8, 2)),
        EqualToDateTime::check(datetime(2020, 8, 2, 0, 0)),
    ]);
}

topic!(EqualToTime: DateTime<Utc>, comparison(equal_to = time(1596285240)));

#[tokio::test]
async fn am__validations__comparison_validation__test_validates_comparison_with_equal_to_using_time(
) {
    let _cx = Cx::active_model().await;
    assert_invalid_values_with_error([
        EqualToTime::check(at(1564662840)),
        EqualToTime::check(at(1596285230)),
    ]);
    assert_valid_values([EqualToTime::check(at(1596285240))]);
}

topic!(EqualToString: String, comparison(equal_to = "cat"));

#[tokio::test]
async fn am__validations__comparison_validation__test_validates_comparison_with_equal_to_using_string(
) {
    let _cx = Cx::active_model().await;
    assert_invalid_values_with_error([
        EqualToString::check("dog".to_owned()),
        EqualToString::check("whale".to_owned()),
    ]);
    assert_valid_values([EqualToString::check("cat".to_owned())]);
}

topic!(LessThanNumeric: i64, comparison(less_than = 10));

#[tokio::test]
async fn am__validations__comparison_validation__test_validates_comparison_with_less_than_using_numeric(
) {
    let _cx = Cx::active_model().await;
    assert_invalid_values_with_error([LessThanNumeric::check(11), LessThanNumeric::check(10)]);
    assert_valid_values([
        LessThanNumeric::check(-12),
        LessThanNumeric::check(-5),
        LessThanNumeric::check(5),
    ]);
}

topic!(LessThanDate: NaiveDate, comparison(less_than = date(2020, 8, 2)));
topic!(LessThanDateTime: DateTime<Utc>, comparison(less_than = date(2020, 8, 2)));

#[tokio::test]
async fn am__validations__comparison_validation__test_validates_comparison_with_less_than_using_date(
) {
    let _cx = Cx::active_model().await;
    assert_invalid_values_with_error([
        LessThanDate::check(date(2020, 8, 2)),
        LessThanDate::check(date(2020, 8, 3)),
        LessThanDateTime::check(datetime(2020, 8, 2, 12, 34)),
    ]);
    assert_valid_values([
        LessThanDate::check(date(2019, 8, 3)),
        LessThanDate::check(date(2020, 7, 3)),
        LessThanDate::check(date(2020, 8, 1)),
        LessThanDateTime::check(datetime(2020, 8, 1, 12, 34)),
    ]);
}

topic!(LessThanTime: DateTime<Utc>, comparison(less_than = time(1596285240)));

#[tokio::test]
async fn am__validations__comparison_validation__test_validates_comparison_with_less_than_using_time(
) {
    let _cx = Cx::active_model().await;
    assert_invalid_values_with_error([
        LessThanTime::check(at(1596371640)),
        LessThanTime::check(at(1596393000)),
    ]);
    assert_valid_values([
        LessThanTime::check(at(1596285239)),
        LessThanTime::check(at(1593714600)),
    ]);
}

topic!(LessThanString: String, comparison(less_than = "dog"));

#[tokio::test]
async fn am__validations__comparison_validation__test_validates_comparison_with_less_than_using_string(
) {
    let _cx = Cx::active_model().await;
    assert_invalid_values_with_error([LessThanString::check("whale".to_owned())]);
    assert_valid_values([
        LessThanString::check("ant".to_owned()),
        LessThanString::check("cat".to_owned()),
    ]);
}

topic!(LessThanOrEqualToNumeric: i64, comparison(less_than_or_equal_to = 10));

#[tokio::test]
async fn am__validations__comparison_validation__test_validates_comparison_with_less_than_or_equal_to_using_numeric(
) {
    let _cx = Cx::active_model().await;
    assert_invalid_values_with_error([LessThanOrEqualToNumeric::check(12)]);
    assert_valid_values([
        LessThanOrEqualToNumeric::check(-11),
        LessThanOrEqualToNumeric::check(5),
        LessThanOrEqualToNumeric::check(10),
    ]);
}

topic!(LessThanOrEqualToDate: NaiveDate, comparison(less_than_or_equal_to = date(2020, 8, 2)));
topic!(LessThanOrEqualToDateTime: DateTime<Utc>, comparison(less_than_or_equal_to = date(2020, 8, 2)));

#[tokio::test]
async fn am__validations__comparison_validation__test_validates_comparison_with_less_than_or_equal_to_using_date(
) {
    let _cx = Cx::active_model().await;
    assert_invalid_values_with_error([
        LessThanOrEqualToDate::check(date(2020, 8, 3)),
        LessThanOrEqualToDateTime::check(datetime(2020, 8, 2, 12, 34)),
    ]);
    assert_valid_values([
        LessThanOrEqualToDate::check(date(2019, 8, 3)),
        LessThanOrEqualToDate::check(date(2020, 7, 3)),
        LessThanOrEqualToDate::check(date(2020, 8, 1)),
        LessThanOrEqualToDate::check(date(2020, 8, 2)),
        LessThanOrEqualToDateTime::check(datetime(2020, 8, 1, 12, 34)),
    ]);
}

topic!(LessThanOrEqualToTime: DateTime<Utc>, comparison(less_than_or_equal_to = time(1596285240)));

#[tokio::test]
async fn am__validations__comparison_validation__test_validates_comparison_with_less_than_or_equal_to_using_time(
) {
    let _cx = Cx::active_model().await;
    assert_invalid_values_with_error([
        LessThanOrEqualToTime::check(at(1598963640)),
        LessThanOrEqualToTime::check(at(1596285241)),
    ]);
    assert_valid_values([
        LessThanOrEqualToTime::check(at(1596285240)),
        LessThanOrEqualToTime::check(at(1596285230)),
    ]);
}

topic!(LessThanOrEqualToString: String, comparison(less_than_or_equal_to = "dog"));

#[tokio::test]
async fn am__validations__comparison_validation__test_validates_comparison_with_less_than_or_equal_to_using_string(
) {
    let _cx = Cx::active_model().await;
    assert_invalid_values_with_error([LessThanOrEqualToString::check("whale".to_owned())]);
    assert_valid_values([
        LessThanOrEqualToString::check("ant".to_owned()),
        LessThanOrEqualToString::check("cat".to_owned()),
        LessThanOrEqualToString::check("dog".to_owned()),
    ]);
}

topic!(OtherThanNumeric: i64, comparison(other_than = 10));

#[tokio::test]
async fn am__validations__comparison_validation__test_validates_comparison_with_other_than_using_numeric(
) {
    let _cx = Cx::active_model().await;
    assert_invalid_values_with_error([OtherThanNumeric::check(10)]);
    assert_valid_values([
        OtherThanNumeric::check(-12),
        OtherThanNumeric::check(5),
        OtherThanNumeric::check(11),
    ]);
}

topic!(OtherThanDate: NaiveDate, comparison(other_than = date(2020, 8, 2)));
topic!(OtherThanDateTime: DateTime<Utc>, comparison(other_than = date(2020, 8, 2)));

#[tokio::test]
async fn am__validations__comparison_validation__test_validates_comparison_with_other_than_using_date(
) {
    let _cx = Cx::active_model().await;
    assert_invalid_values_with_error([
        OtherThanDate::check(date(2020, 8, 2)),
        OtherThanDateTime::check(datetime(2020, 8, 2, 0, 0)),
    ]);
    assert_valid_values([
        OtherThanDate::check(date(2019, 8, 3)),
        OtherThanDate::check(date(2020, 7, 3)),
        OtherThanDate::check(date(2020, 8, 1)),
        OtherThanDateTime::check(datetime(2020, 8, 1, 12, 34)),
        OtherThanDate::check(date(2020, 8, 3)),
        OtherThanDateTime::check(datetime(2020, 8, 2, 12, 34)),
    ]);
}

topic!(OtherThanTime: DateTime<Utc>, comparison(other_than = time(1596285240)));

#[tokio::test]
async fn am__validations__comparison_validation__test_validates_comparison_with_other_than_using_time(
) {
    let _cx = Cx::active_model().await;
    assert_invalid_values_with_error([OtherThanTime::check(at(1596285240))]);
    assert_valid_values([
        OtherThanTime::check(at(1564662840)),
        OtherThanTime::check(at(1596285230)),
    ]);
}

topic!(OtherThanString: String, comparison(other_than = "whale"));

#[tokio::test]
async fn am__validations__comparison_validation__test_validates_comparison_with_other_than_using_string(
) {
    let _cx = Cx::active_model().await;
    assert_invalid_values_with_error([OtherThanString::check("whale".to_owned())]);
    assert_valid_values([
        OtherThanString::check("ant".to_owned()),
        OtherThanString::check("cat".to_owned()),
        OtherThanString::check("dog".to_owned()),
    ]);
}

topic!(ProcDate: NaiveDate, comparison(greater_than_or_equal_to = |topic| requested(topic)));
topic!(ProcDateTime: DateTime<Utc>, comparison(greater_than_or_equal_to = |topic| requested(topic)));

#[tokio::test]
async fn am__validations__comparison_validation__test_validates_comparison_with_proc() {
    let _cx = Cx::active_model().await;
    assert_invalid_values_with_error([
        ProcDate::check(date(2020, 7, 1)),
        ProcDate::check(date(2019, 7, 1)),
        ProcDateTime::check(datetime(2020, 7, 1, 22, 34)),
    ]);
    assert_valid_values([
        ProcDate::check(date(2020, 8, 2)),
        ProcDateTime::check(datetime(2021, 8, 1, 0, 0)),
    ]);
}

topic!(LambdaDate: NaiveDate, comparison(greater_than_or_equal_to = || date(2020, 8, 1)));
topic!(LambdaDateTime: DateTime<Utc>, comparison(greater_than_or_equal_to = || date(2020, 8, 1)));

#[tokio::test]
async fn am__validations__comparison_validation__test_validates_comparison_with_lambda() {
    let _cx = Cx::active_model().await;
    assert_invalid_values_with_error([
        LambdaDate::check(date(2020, 7, 1)),
        LambdaDate::check(date(2019, 7, 1)),
        LambdaDateTime::check(datetime(2020, 7, 1, 22, 34)),
    ]);
    assert_valid_values([
        LambdaDate::check(date(2020, 8, 2)),
        LambdaDateTime::check(datetime(2021, 8, 1, 0, 0)),
    ]);
}

topic!(MethodDate: NaiveDate, comparison(greater_than_or_equal_to = requested));
topic!(MethodDateTime: DateTime<Utc>, comparison(greater_than_or_equal_to = requested));

#[tokio::test]
async fn am__validations__comparison_validation__test_validates_comparison_with_method() {
    let _cx = Cx::active_model().await;
    assert_invalid_values_with_error([
        MethodDate::check(date(2020, 7, 1)),
        MethodDate::check(date(2019, 7, 1)),
        MethodDateTime::check(datetime(2020, 7, 1, 22, 34)),
    ]);
    assert_valid_values([
        MethodDate::check(date(2020, 8, 2)),
        MethodDateTime::check(datetime(2021, 8, 1, 0, 0)),
    ]);
}

topic!(CustomCompare: Attr<CustomType>, comparison(greater_than_or_equal_to = custom(1150)));

#[tokio::test]
async fn am__validations__comparison_validation__test_validates_comparison_with_custom_compare() {
    let _cx = Cx::active_model().await;
    assert_invalid_values([
        CustomCompare::check(custom(530)),
        CustomCompare::check(custom(2325)),
    ]);
    assert_valid_values([
        CustomCompare::check(custom(575)),
        CustomCompare::check(custom(250)),
        CustomCompare::check(custom(1999)),
    ]);
}

topic!(BlankAllowed: String, comparison(greater_than = "cat"), allow_blank);

#[tokio::test]
async fn am__validations__comparison_validation__test_validates_comparison_with_blank_allowed() {
    let _cx = Cx::active_model().await;
    assert_invalid_values([BlankAllowed::check("ant".to_owned())]);
    assert_valid_values([
        BlankAllowed::check(None),
        BlankAllowed::check("".to_owned()),
    ]);
}

topic!(NilAllowed: i64, comparison(less_than = 100), allow_nil);

#[tokio::test]
async fn am__validations__comparison_validation__test_validates_comparison_with_nil_allowed() {
    let _cx = Cx::active_model().await;
    assert_invalid_values([NilAllowed::check(200)]);
    assert_valid_values([NilAllowed::check(None), NilAllowed::check(50)]);
}

topic!(MultipleValues: i64, comparison(other_than = 17, greater_than = 13));

#[tokio::test]
async fn am__validations__comparison_validation__test_validates_comparison_of_multiple_values() {
    let _cx = Cx::active_model().await;
    assert_invalid_values([
        MultipleValues::check(12),
        MultipleValues::check(None),
        MultipleValues::check(17),
    ]);
    assert_valid_values([MultipleValues::check(15)]);
}
