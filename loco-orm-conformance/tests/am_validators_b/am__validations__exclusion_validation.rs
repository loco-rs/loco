//! `validations/exclusion_validation_test.rb`.

use std::sync::LazyLock;

use chrono::{DateTime, Days, Utc};
use loco_orm_conformance::prelude::*;

use crate::am__validations__inclusion_validation::{invalid, valid};

/// `Topic.validates_exclusion_of(:title, in: %w( abe monkey ))`.
#[model(primary_key = none)]
struct Topic {
    #[validate(exclusion = ["abe", "monkey"])]
    title: Option<String>,
    content: Option<String>,
}

#[tokio::test]
async fn am__validations__exclusion_validation__test_validates_exclusion_of() {
    let _cx = Cx::active_model().await;
    let topic = |title: &str| {
        Topic::new()
            .set(Topic::title, title)
            .set(Topic::content, "abc")
            .validate()
    };
    valid("L17", &topic("something"));
    invalid("L18", &topic("monkey"));
}

/// `validates_exclusion_of(:title, in: .., message: "option %{value} is restricted")`.
#[model(primary_key = none)]
struct TopicMessage {
    #[validate(exclusion(list = ["abe", "monkey"], message = "option %{value} is restricted"))]
    title: Option<String>,
    content: Option<String>,
}

#[tokio::test]
async fn am__validations__exclusion_validation__test_validates_exclusion_of_with_formatted_message()
{
    let _cx = Cx::active_model().await;
    // `assert Topic.new(..)`: there is a topic; Rails does not validate it.
    let topic = TopicMessage::new()
        .set(TopicMessage::title, "something")
        .set(TopicMessage::content, "abc");
    check_held("L24", &["assert"], topic.validate().is_ok());

    let t = TopicMessage::new()
        .set(TopicMessage::title, "monkey")
        .validate();
    invalid("L27", &t);
    let errors = t.unwrap_err();
    check("L28", &!errors.on(TopicMessage::title).is_empty());
    check("L29", &errors.on(TopicMessage::title).to_vec());
}

/// `Topic.validates_exclusion_of(:title, within: %w( abe monkey ))`.
#[model(primary_key = none)]
struct TopicWithin {
    #[validate(exclusion(within = ["abe", "monkey"]))]
    title: Option<String>,
    content: Option<String>,
}

#[tokio::test]
async fn am__validations__exclusion_validation__test_validates_exclusion_of_with_within_option() {
    let _cx = Cx::active_model().await;
    let topic = TopicWithin::new()
        .set(TopicWithin::title, "something")
        .set(TopicWithin::content, "abc");
    check_held("L35", &["assert"], topic.validate().is_ok());

    let t = TopicWithin::new()
        .set(TopicWithin::title, "monkey")
        .validate();
    invalid("L38", &t);
    check("L39", &!t.unwrap_err().on(TopicWithin::title).is_empty());
}

/// `Person.validates_exclusion_of :karma, in: %w( abe monkey )`.
#[model(primary_key = none)]
struct Person {
    #[validate(exclusion = ["abe", "monkey"])]
    karma: Option<String>,
}

#[tokio::test]
async fn am__validations__exclusion_validation__test_validates_exclusion_of_for_ruby_class() {
    let _cx = Cx::active_model().await;
    let p = Person::new().set(Person::karma, "abe").validate();
    invalid("L47", &p);
    check("L49", &p.unwrap_err().on(Person::karma).to_vec());
    valid("L52", &Person::new().set(Person::karma, "Lifo").validate());
}

/// `in: lambda { |topic| topic.author_name == "sikachu" ? .. : .. }`.
#[model(primary_key = none)]
struct TopicListBy {
    #[validate(exclusion(list_by = |topic| {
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
async fn am__validations__exclusion_validation__test_validates_exclusion_of_with_lambda() {
    let _cx = Cx::active_model().await;
    let titled = |title: &str| {
        TopicListBy::new()
            .set(TopicListBy::title, title)
            .set(TopicListBy::author_name, "sikachu")
            .validate()
    };
    invalid("L63", &titled("elephant"));
    valid("L66", &titled("wasabi"));
}

/// `in: lambda { %w( monkey elephant ) }`.
#[model(primary_key = none)]
struct TopicListFn {
    #[validate(exclusion(list_by = |_| ["monkey", "elephant"]))]
    title: Option<String>,
}

#[tokio::test]
async fn am__validations__exclusion_validation__test_validates_exclusion_of_with_lambda_without_arguments(
) {
    let _cx = Cx::active_model().await;
    let titled = |title: &str| TopicListFn::new().set(TopicListFn::title, title).validate();
    invalid("L74", &titled("monkey"));
    valid("L77", &titled("wasabi"));
}

/// `Topic.validates_exclusion_of :content, in: ("a".."g")`.
#[model(primary_key = none)]
struct TopicTextRange {
    #[validate(exclusion = "a"..="g")]
    content: Option<String>,
}

#[tokio::test]
async fn am__validations__exclusion_validation__test_validates_exclusion_of_with_range() {
    let _cx = Cx::active_model().await;
    let topic = |content: &str| {
        TopicTextRange::new()
            .set(TopicTextRange::content, content)
            .validate()
    };
    invalid("L83", &topic("g"));
    valid("L84", &topic("h"));
}

/// `Topic.validates_exclusion_of(:raw_price, in: ..range_end)`.
#[model(primary_key = none)]
struct TopicUpTo {
    title: Option<String>,
    #[validate(exclusion = ..=1000)]
    raw_price: Option<i64>,
}

#[tokio::test]
async fn am__validations__exclusion_validation__test_validates_exclusion_of_beginless_numeric_range(
) {
    let _cx = Cx::active_model().await;
    let priced = |price: i64| {
        TopicUpTo::new()
            .set(TopicUpTo::title, "aaa")
            .set(TopicUpTo::raw_price, price)
            .validate()
    };
    invalid("L90", &priced(-100));
    invalid("L91", &priced(0));
    invalid("L92", &priced(100));
    valid("L93", &priced(2000));
    invalid("L94", &priced(1000));
}

/// `Topic.validates_exclusion_of(:raw_price, in: range_begin..)`.
#[model(primary_key = none)]
struct TopicFrom {
    title: Option<String>,
    #[validate(exclusion = 0..)]
    raw_price: Option<i64>,
}

#[tokio::test]
async fn am__validations__exclusion_validation__test_validates_exclusion_of_endless_numeric_range()
{
    let _cx = Cx::active_model().await;
    let priced = |price: i64| {
        TopicFrom::new()
            .set(TopicFrom::title, "aaa")
            .set(TopicFrom::raw_price, price)
            .validate()
    };
    valid("L100", &priced(-1));
    valid("L101", &priced(-100));
    invalid("L102", &priced(100));
    invalid("L103", &priced(2000));
    invalid("L104", &priced(0));
}

fn days_ago(days: u64) -> DateTime<Utc> {
    Utc::now() - Days::new(days)
}

/// `6.days.ago..2.days.ago`.
static TIMES: LazyLock<(DateTime<Utc>, DateTime<Utc>)> =
    LazyLock::new(|| (days_ago(6), days_ago(2)));

/// `Topic.validates_exclusion_of :created_at, in: 6.days.ago..2.days.ago`.
#[model(primary_key = none)]
struct TopicTimeRange {
    #[validate(exclusion = TIMES.0..=TIMES.1)]
    created_at: Option<DateTime<Utc>>,
}

#[tokio::test]
async fn am__validations__exclusion_validation__test_validates_exclusion_of_with_time_range() {
    let _cx = Cx::active_model().await;
    let created = |days: u64| {
        TopicTimeRange::new()
            .set(TopicTimeRange::created_at, days_ago(days))
            .validate()
    };
    invalid("L110", &created(5));
    invalid("L111", &created(3));
    valid("L112", &created(7));
    valid("L113", &created(1));
}

/// `in: :reserved_karmas`: a method of the person. Ruby gives each person a method of its own; here it
/// reads what the person holds.
#[model(primary_key = none)]
pub struct PersonOwnList {
    #[validate(exclusion(list_by = reserved_karmas))]
    karma: Option<String>,
    #[transient]
    karmas: Vec<String>,
}

fn reserved_karmas(person: &Draft<'_, PersonOwnList>) -> Vec<String> {
    person.get(PersonOwnList::karmas).unwrap_or_default()
}

#[tokio::test]
async fn am__validations__exclusion_validation__test_validates_inclusion_of_with_symbol() {
    let _cx = Cx::active_model().await;
    let abe = |karmas: Vec<String>| {
        PersonOwnList::new()
            .set(PersonOwnList::karma, "abe")
            .set(PersonOwnList::karmas, karmas)
            .validate()
    };
    let p = abe(vec!["abe".to_owned()]);
    invalid("L126", &p);
    check("L127", &p.unwrap_err().on(PersonOwnList::karma).to_vec());
    valid("L136", &abe(Vec::new()));
}
