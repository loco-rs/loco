//! `validations/format_validation_test.rb`. The declarations that raise ArgumentError do not compile: `tests/ui/`.

use loco_orm_conformance::oracle::check_holds;
use loco_orm_conformance::oracle::unchecked;
use loco_orm_conformance::prelude::*;
use regex::Regex;

use crate::am__validations__inclusion_validation::{invalid, valid};

/// `validates_format_of(:title, :content, with: /\AValidation\smacros \w+!\z/, message: "is bad data")`.
#[model(primary_key = none)]
struct Topic {
    #[validate(format(with = r"\AValidation\smacros \w+!\z", message = "is bad data"))]
    title: Option<String>,
    #[validate(format(with = r"\AValidation\smacros \w+!\z", message = "is bad data"))]
    content: Option<String>,
}

#[tokio::test]
async fn am__validations__format_validation__test_validate_format() {
    let _cx = Cx::active_model().await;
    let topic = |title: &str| {
        Topic::new()
            .set(Topic::title, title)
            .set(Topic::content, "Validation macros rule!")
            .validate()
    };
    let t = topic("i'm incorrect");
    invalid("L17", &t);
    let errors = t.unwrap_err();
    check("L18", &errors.on(Topic::title).to_vec());
    check("L19", &errors.on(Topic::content).to_vec());

    let t = topic("Validation macros rule!");
    valid("L23", &t);
    check(
        "L24",
        &t.err().unwrap_or_default().on(Topic::title).to_vec(),
    );
    // See `tests/ui/am__validations__format_validation__test_validate_format_of_without_any_regexp_should_raise_error.rs`.
    unchecked(
        "L26",
        &["assert_raises"],
        "a format rule without a pattern does not compile",
    );
}

/// `validates_format_of(:title, with: .., allow_blank: true)`.
#[model(primary_key = none)]
struct TopicAllowBlank {
    #[validate(format = r"\AValidation\smacros \w+!\z", allow_blank)]
    title: Option<String>,
}

#[tokio::test]
async fn am__validations__format_validation__test_validate_format_with_allow_blank() {
    let _cx = Cx::active_model().await;
    let topic = |title: Option<&str>| {
        TopicAllowBlank::new()
            .set(TopicAllowBlank::title, title.map(str::to_owned))
            .validate()
    };
    invalid("L31", &topic(Some("Shouldn't be valid")));
    valid("L32", &topic(Some("")));
    valid("L33", &topic(None));
    valid("L34", &topic(Some("Validation macros rule!")));
}

/// `validates_format_of(:title, :content, with: /\A[1-9][0-9]*\z/, message: "is bad data")`.
#[model(primary_key = none)]
struct TopicNumeric {
    #[validate(format(with = r"\A[1-9][0-9]*\z", message = "is bad data"))]
    title: Option<String>,
    #[validate(format(with = r"\A[1-9][0-9]*\z", message = "is bad data"))]
    content: Option<String>,
}

#[tokio::test]
async fn am__validations__format_validation__test_validate_format_numeric() {
    let _cx = Cx::active_model().await;
    let topic = |title: &str| {
        TopicNumeric::new()
            .set(TopicNumeric::title, title)
            .set(TopicNumeric::content, "6789")
            .validate()
    };
    let t = topic("72x");
    invalid("L42", &t);
    let errors = t.unwrap_err();
    check("L44", &errors.on(TopicNumeric::title).to_vec());
    check("L45", &errors.on(TopicNumeric::content).to_vec());

    invalid("L48", &topic("-11"));
    invalid("L51", &topic("03"));
    invalid("L54", &topic("z44"));
    invalid("L57", &topic("5v7"));

    let t = topic("1");
    valid("L61", &t);
    check(
        "L62",
        &t.err().unwrap_or_default().on(TopicNumeric::title).to_vec(),
    );
}

/// `validates_format_of(:title, with: /\AValid Title\z/, message: "can't be %{value}")`.
#[model(primary_key = none)]
struct TopicMessage {
    #[validate(format(with = r"\AValid Title\z", message = "can't be %{value}"))]
    title: Option<String>,
}

#[tokio::test]
async fn am__validations__format_validation__test_validate_format_with_formatted_message() {
    let _cx = Cx::active_model().await;
    let t = TopicMessage::new()
        .set(TopicMessage::title, "Invalid title")
        .validate();
    invalid("L68", &t);
    check("L69", &t.unwrap_err().on(TopicMessage::title).to_vec());
}

/// `validates_format_of(:title, with: /^Valid Title$/, multiline: true)`. Ruby's `^` and `$` are Rust's under
/// the `m` flag.
#[model(primary_key = none)]
struct TopicMultiline {
    #[validate(format(with = r"(?m)^Valid Title$", multiline))]
    title: Option<String>,
}

#[tokio::test]
async fn am__validations__format_validation__test_validate_format_of_with_multiline_regexp_and_option(
) {
    let _cx = Cx::active_model().await;
    let t = TopicMultiline::new().set(TopicMultiline::title, "x\nValid Title\ny");
    check_holds("L77", t.validate().is_ok());
}

/// `validates_format_of(:title, without: /foo/, message: "should not contain foo")`.
#[model(primary_key = none)]
struct TopicWithout {
    #[validate(format(without = "foo", message = "should not contain foo"))]
    title: Option<String>,
}

#[tokio::test]
async fn am__validations__format_validation__test_validate_format_with_not_option() {
    let _cx = Cx::active_model().await;
    let topic = |title: &str| {
        TopicWithout::new()
            .set(TopicWithout::title, title)
            .validate()
    };
    let t = topic("foobar");
    check_errors("L88", &t);
    check("L88", &t.unwrap_err().on(TopicWithout::title).to_vec());
    let t = topic("something else");
    check_errors("L92", &t);
    check(
        "L92",
        &t.err().unwrap_or_default().on(TopicWithout::title).to_vec(),
    );
}

fn regex(pattern: &str) -> Regex {
    Regex::new(pattern).unwrap()
}

/// `with: lambda { |topic| topic.title == "digit" ? /\A\d+\z/ : /\A\S+\z/ }`.
#[model(primary_key = none)]
struct TopicWithBy {
    title: Option<String>,
    #[validate(format(with_by = |topic| regex(
        if topic.get(TopicWithBy::title).as_deref() == Some("digit") { r"\A\d+\z" } else { r"\A\S+\z" }
    )))]
    content: Option<String>,
}

#[tokio::test]
async fn am__validations__format_validation__test_validates_format_of_with_lambda() {
    let _cx = Cx::active_model().await;
    let topic = |content: &str| {
        TopicWithBy::new()
            .set(TopicWithBy::title, "digit")
            .set(TopicWithBy::content, content)
            .validate()
    };
    invalid("L117", &topic("Pixies"));
    valid("L120", &topic("1234"));
}

/// `with: lambda { /\A[A-Z]/ }`.
#[model(primary_key = none)]
struct TopicWithFn {
    #[validate(format(with_by = |_| regex(r"\A[A-Z]")))]
    title: Option<String>,
}

#[tokio::test]
async fn am__validations__format_validation__test_validates_format_of_with_lambda_without_arguments(
) {
    let _cx = Cx::active_model().await;
    let topic = |title: &str| TopicWithFn::new().set(TopicWithFn::title, title).validate();
    invalid("L128", &topic("lowercase"));
    valid("L131", &topic("Titleized"));
}

/// `without: lambda { |topic| topic.title == "characters" ? /\A\d+\z/ : /\A\S+\z/ }`.
#[model(primary_key = none)]
struct TopicWithoutBy {
    title: Option<String>,
    #[validate(format(without_by = |topic| regex(
        if topic.get(TopicWithoutBy::title).as_deref() == Some("characters") { r"\A\d+\z" } else { r"\A\S+\z" }
    )))]
    content: Option<String>,
}

#[tokio::test]
async fn am__validations__format_validation__test_validates_format_of_without_lambda() {
    let _cx = Cx::active_model().await;
    let topic = |content: &str| {
        TopicWithoutBy::new()
            .set(TopicWithoutBy::title, "characters")
            .set(TopicWithoutBy::content, content)
            .validate()
    };
    invalid("L140", &topic("1234"));
    valid("L143", &topic("Pixies"));
}

/// `without: lambda { /\d/ }`.
#[model(primary_key = none)]
struct TopicWithoutFn {
    #[validate(format(without_by = |_| regex(r"\d")))]
    title: Option<String>,
}

#[tokio::test]
async fn am__validations__format_validation__test_validates_format_of_without_lambda_without_arguments(
) {
    let _cx = Cx::active_model().await;
    let topic = |title: &str| {
        TopicWithoutFn::new()
            .set(TopicWithoutFn::title, title)
            .validate()
    };
    invalid("L151", &topic("With number 123"));
    valid("L154", &topic("Without number"));
}

/// `Person.validates_format_of :karma, with: /\A\d+\z/`.
#[model(primary_key = none)]
struct Person {
    #[validate(format = r"\A\d+\z")]
    karma: Option<String>,
}

#[tokio::test]
async fn am__validations__format_validation__test_validates_format_of_for_ruby_class() {
    let _cx = Cx::active_model().await;
    let p = Person::new().set(Person::karma, "Pixies").validate();
    invalid("L162", &p);
    check("L164", &p.unwrap_err().on(Person::karma).to_vec());
    valid("L167", &Person::new().set(Person::karma, "1234").validate());
}
