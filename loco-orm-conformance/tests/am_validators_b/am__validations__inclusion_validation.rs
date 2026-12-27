//! `validations/inclusion_validation_test.rb`.

use std::sync::LazyLock;

use chrono::{DateTime, Days, Months, NaiveDate, SubsecRound, Utc};
use loco_orm::error::ValidationErrors;
use loco_orm_conformance::oracle::{check_holds, unchecked};
use loco_orm_conformance::prelude::*;

/// `assert_predicate record, :valid?`: the record has no errors.
#[track_caller]
pub fn valid(key: &str, result: &Result<(), ValidationErrors>) {
    check_errors(key, result);
    check(key, &result.is_ok());
}

/// `assert_predicate record, :invalid?`: the record has the recorded errors.
#[track_caller]
pub fn invalid(key: &str, result: &Result<(), ValidationErrors>) {
    check_errors(key, result);
    check(key, &result.is_err());
}

/// `Topic.validates_inclusion_of(:title, in: "aaa".."bbb")`.
#[model(primary_key = none)]
struct TopicTextRange {
    #[validate(inclusion = "aaa"..="bbb")]
    title: Option<String>,
    content: Option<String>,
}

#[tokio::test]
async fn am__validations__inclusion_validation__test_validates_inclusion_of_range() {
    let _cx = Cx::active_model().await;
    let topic = |title: &str| {
        TopicTextRange::new()
            .set(TopicTextRange::title, title)
            .set(TopicTextRange::content, "abc")
            .validate()
    };
    invalid("L15", &topic("bbc"));
    invalid("L16", &topic("aa"));
    invalid("L17", &topic("aaab"));
    valid("L18", &topic("aaa"));
    valid("L19", &topic("abc"));
    valid("L20", &topic("bbb"));
}

/// The current time, in the microseconds a timestamp column holds.
fn now() -> DateTime<Utc> {
    Utc::now().trunc_subsecs(6)
}

fn months_ago(months: u32) -> DateTime<Utc> {
    now() - Months::new(months)
}

/// `range_begin = 1.year.ago`, `range_end = Time.now`.
static TIMES: LazyLock<(DateTime<Utc>, DateTime<Utc>)> = LazyLock::new(|| (months_ago(12), now()));

/// `Topic.validates_inclusion_of(:created_at, in: range_begin..range_end)`.
#[model(primary_key = none)]
struct TopicTimeRange {
    title: Option<String>,
    #[validate(inclusion = TIMES.0..=TIMES.1)]
    created_at: Option<DateTime<Utc>>,
}

fn at(created_at: DateTime<Utc>) -> Result<(), ValidationErrors> {
    TopicTimeRange::new()
        .set(TopicTimeRange::title, "aaa")
        .set(TopicTimeRange::created_at, created_at)
        .validate()
}

#[tokio::test]
async fn am__validations__inclusion_validation__test_validates_inclusion_of_time_range() {
    let _cx = Cx::active_model().await;
    LazyLock::force(&TIMES);
    invalid("L27", &at(months_ago(24)));
    valid("L28", &at(months_ago(3)));
    invalid("L29", &at(Utc::now() + Days::new(37 * 7)));
    valid("L30", &at(TIMES.0));
    valid("L31", &at(TIMES.1));
}

/// `range_begin = 1.year.until(Date.today)`, `range_end = Date.today`.
static DATES: LazyLock<(NaiveDate, NaiveDate)> =
    LazyLock::new(|| (months_ago(12).date_naive(), Utc::now().date_naive()));

/// `Topic.validates_inclusion_of(:created_at, in: range_begin..range_end)`, with dates.
#[model(primary_key = none)]
struct TopicDateRange {
    title: Option<String>,
    #[validate(inclusion = DATES.0..=DATES.1)]
    #[timestamp(none)]
    created_at: Option<NaiveDate>,
}

#[tokio::test]
async fn am__validations__inclusion_validation__test_validates_inclusion_of_date_range() {
    let _cx = Cx::active_model().await;
    let on = |date: NaiveDate| {
        TopicDateRange::new()
            .set(TopicDateRange::title, "aaa")
            .set(TopicDateRange::created_at, date)
            .validate()
    };
    let today = DATES.1;
    invalid("L38", &on(today - Months::new(24)));
    valid("L39", &on(today - Months::new(3)));
    invalid("L40", &on(today + Days::new(37 * 7)));
    valid("L41", &on(today - Months::new(12)));
    valid("L42", &on(today));
    valid("L43", &on(DATES.0));
    valid("L44", &on(DATES.1));
}

/// Ruby's `DateTime` and `Time` are both `DateTime<Utc>` here.
#[tokio::test]
async fn am__validations__inclusion_validation__test_validates_inclusion_of_date_time_range() {
    let _cx = Cx::active_model().await;
    LazyLock::force(&TIMES);
    invalid("L51", &at(months_ago(24)));
    valid("L52", &at(months_ago(3)));
    invalid("L53", &at(Utc::now() + Days::new(37 * 7)));
    valid("L54", &at(TIMES.0));
    valid("L55", &at(TIMES.1));
}

/// `Topic.validates_inclusion_of(:raw_price, in: ..range_end)`.
#[model(primary_key = none)]
struct TopicUpTo {
    title: Option<String>,
    #[validate(inclusion = ..=1000)]
    raw_price: Option<i64>,
}

#[tokio::test]
async fn am__validations__inclusion_validation__test_validates_inclusion_of_beginless_numeric_range(
) {
    let _cx = Cx::active_model().await;
    let priced = |price: i64| {
        TopicUpTo::new()
            .set(TopicUpTo::title, "aaa")
            .set(TopicUpTo::raw_price, price)
            .validate()
    };
    valid("L61", &priced(-100));
    valid("L62", &priced(0));
    valid("L63", &priced(100));
    invalid("L64", &priced(2000));
    valid("L65", &priced(1000));
}

/// `Topic.validates_inclusion_of(:raw_price, in: range_begin..)`.
#[model(primary_key = none)]
struct TopicFrom {
    title: Option<String>,
    #[validate(inclusion = 0..)]
    raw_price: Option<i64>,
}

#[tokio::test]
async fn am__validations__inclusion_validation__test_validates_inclusion_of_endless_numeric_range()
{
    let _cx = Cx::active_model().await;
    let priced = |price: i64| {
        TopicFrom::new()
            .set(TopicFrom::title, "aaa")
            .set(TopicFrom::raw_price, price)
            .validate()
    };
    invalid("L71", &priced(-1));
    invalid("L72", &priced(-100));
    valid("L73", &priced(100));
    valid("L74", &priced(2000));
    valid("L75", &priced(0));
}

/// `Topic.validates_inclusion_of(:title, in: "hi!")`, `in: {}` and `in: []`: anything that answers whether it
/// includes a value.
#[model(primary_key = none)]
struct TopicOddLists {
    #[validate(inclusion = "hi!")]
    in_text: Option<String>,
    #[validate(inclusion = Vec::<String>::new())]
    in_nothing: Option<String>,
}

#[tokio::test]
async fn am__validations__inclusion_validation__test_validates_inclusion_of() {
    let _cx = Cx::active_model().await;
    let topic = |title: Option<&str>, content: &str| {
        TopicWithin::new()
            .set(TopicWithin::title, title.map(str::to_owned))
            .set(TopicWithin::content, content)
            .validate()
    };
    invalid("L81", &topic(Some("a!"), "abc"));
    invalid("L82", &topic(Some("a b"), "abc"));
    invalid("L83", &topic(None, "def"));

    let content = "I know you are but what am I?";
    valid("L86", &topic(Some("a"), content));
    let t = topic(Some("uhoh"), content);
    invalid("L88", &t);
    let errors = t.unwrap_err();
    check("L89", &!errors.on(TopicWithin::title).is_empty());
    check("L90", &errors.on(TopicWithin::title).to_vec());

    let ui = "does not compile: `tests/ui/vb_inclusion_without_a_list.rs` of loco-orm";
    unchecked("L92", &["assert_raises"], ui);
    unchecked("L93", &["assert_raises"], ui);
    let odd = TopicOddLists::new()
        .set(TopicOddLists::in_text, "hi")
        .set(TopicOddLists::in_nothing, "hi")
        .validate()
        .unwrap_err();
    check_holds("L95", odd.on(TopicOddLists::in_text).is_empty());
    check_holds("L96", odd.on(TopicOddLists::in_nothing).len() == 1);
    check_holds("L97", odd.on(TopicOddLists::in_nothing).len() == 1);
}

/// `Topic.validates_inclusion_of(:title, in: %w( a b c d e f g ), allow_nil: true)`.
#[model(primary_key = none)]
struct TopicAllowNil {
    #[validate(inclusion = ["a", "b", "c", "d", "e", "f", "g"], allow_nil)]
    title: Option<String>,
    content: Option<String>,
}

#[tokio::test]
async fn am__validations__inclusion_validation__test_validates_inclusion_of_with_allow_nil() {
    let _cx = Cx::active_model().await;
    let topic = |title: Option<&str>| {
        TopicAllowNil::new()
            .set(TopicAllowNil::title, title.map(str::to_owned))
            .set(TopicAllowNil::content, "abc")
            .validate()
    };
    invalid("L103", &topic(Some("a!")));
    invalid("L104", &topic(Some("")));
    valid("L105", &topic(None));
}

/// `validates_inclusion_of(:title, in: .., message: "option %{value} is not in the list")`.
#[model(primary_key = none)]
struct TopicMessage {
    #[validate(inclusion(
        list = ["a", "b", "c", "d", "e", "f", "g"],
        message = "option %{value} is not in the list"
    ))]
    title: Option<String>,
    content: Option<String>,
}

#[tokio::test]
async fn am__validations__inclusion_validation__test_validates_inclusion_of_with_formatted_message()
{
    let _cx = Cx::active_model().await;
    let topic = |title: &str| {
        TopicMessage::new()
            .set(TopicMessage::title, title)
            .set(TopicMessage::content, "abc")
            .validate()
    };
    valid("L111", &topic("a"));
    let t = topic("uhoh");
    invalid("L114", &t);
    let errors = t.unwrap_err();
    check("L115", &!errors.on(TopicMessage::title).is_empty());
    check("L116", &errors.on(TopicMessage::title).to_vec());
}

/// `Topic.validates_inclusion_of(:title, within: %w( a b c d e f g ))`.
#[model(primary_key = none)]
struct TopicWithin {
    #[validate(inclusion(within = ["a", "b", "c", "d", "e", "f", "g"]))]
    title: Option<String>,
    content: Option<String>,
}

#[tokio::test]
async fn am__validations__inclusion_validation__test_validates_inclusion_of_with_within_option() {
    let _cx = Cx::active_model().await;
    let topic = |title: &str| {
        TopicWithin::new()
            .set(TopicWithin::title, title)
            .set(TopicWithin::content, "abc")
            .validate()
    };
    valid("L122", &topic("a"));
    let t = topic("uhoh");
    invalid("L125", &t);
    check("L126", &!t.unwrap_err().on(TopicWithin::title).is_empty());
}

/// `Person.validates_inclusion_of :karma, in: %w( abe monkey )`.
#[model(primary_key = none)]
struct Person {
    #[validate(inclusion = ["abe", "monkey"])]
    karma: Option<String>,
}

#[tokio::test]
async fn am__validations__inclusion_validation__test_validates_inclusion_of_for_ruby_class() {
    let _cx = Cx::active_model().await;
    let p = Person::new().set(Person::karma, "Lifo").validate();
    invalid("L134", &p);
    check("L136", &p.unwrap_err().on(Person::karma).to_vec());
    valid(
        "L139",
        &Person::new().set(Person::karma, "monkey").validate(),
    );
}

/// `in: lambda { |topic| topic.author_name == "sikachu" ? .. : .. }`.
#[model(primary_key = none)]
struct TopicListBy {
    #[validate(inclusion(list_by = |topic| {
        if topic.get(TopicListBy::author_name).as_deref() == Some("sikachu") {
            ["monkey", "elephant"]
        } else {
            ["abe", "wasabi"]
        }
    }))]
    title: Option<String>,
    author_name: Option<String>,
}

#[tokio::test]
async fn am__validations__inclusion_validation__test_validates_inclusion_of_with_lambda() {
    let _cx = Cx::active_model().await;
    let titled = |title: &str| {
        TopicListBy::new()
            .set(TopicListBy::title, title)
            .set(TopicListBy::author_name, "sikachu")
            .validate()
    };
    invalid("L150", &titled("wasabi"));
    valid("L153", &titled("elephant"));
}

/// `in: lambda { %w( monkey elephant ) }`: the list is an expression, evaluated by each validation.
#[model(primary_key = none)]
struct TopicListFn {
    #[validate(inclusion(list_by = |_| ["monkey", "elephant"]))]
    title: Option<String>,
}

#[tokio::test]
async fn am__validations__inclusion_validation__test_validates_inclusion_of_with_lambda_without_arguments(
) {
    let _cx = Cx::active_model().await;
    let titled = |title: &str| TopicListFn::new().set(TopicListFn::title, title).validate();
    invalid("L161", &titled("wasabi"));
    valid("L164", &titled("elephant"));
}

/// `in: :available_karmas`: a method of the person. Ruby gives each person a method of its own; here it
/// reads what the person holds.
#[model(primary_key = none)]
pub struct PersonOwnList {
    #[validate(inclusion(list_by = available_karmas))]
    karma: Option<String>,
    #[transient]
    karmas: Vec<String>,
}

fn available_karmas(person: &Draft<'_, PersonOwnList>) -> Vec<String> {
    person.get(PersonOwnList::karmas).unwrap_or_default()
}

#[tokio::test]
async fn am__validations__inclusion_validation__test_validates_inclusion_of_with_symbol() {
    let _cx = Cx::active_model().await;
    let lifo = |karmas: &[&str]| {
        PersonOwnList::new()
            .set(PersonOwnList::karma, "Lifo")
            .set(
                PersonOwnList::karmas,
                karmas.iter().map(ToString::to_string).collect::<Vec<_>>(),
            )
            .validate()
    };
    let p = lifo(&[]);
    invalid("L177", &p);
    check("L178", &p.unwrap_err().on(PersonOwnList::karma).to_vec());
    valid("L187", &lifo(&["Lifo"]));
}

/// `Person.validates_inclusion_of :karma, in: %w( abe monkey )`, for a person whose karma is a list.
#[model(primary_key = none)]
struct PersonKarmas {
    #[validate(inclusion = ["abe", "monkey"])]
    karma: Option<Vec<String>>,
}

#[tokio::test]
async fn am__validations__inclusion_validation__test_validates_inclusion_of_with_array_value() {
    let _cx = Cx::active_model().await;
    let person = |karma: [&str; 2]| {
        PersonKarmas::new()
            .set(PersonKarmas::karma, karma.map(str::to_owned).to_vec())
            .validate()
    };
    let p = person(["Lifo", "monkey"]);
    invalid("L198", &p);
    check("L199", &p.unwrap_err().on(PersonKarmas::karma).to_vec());
    valid("L204", &person(["abe", "monkey"]));
}
