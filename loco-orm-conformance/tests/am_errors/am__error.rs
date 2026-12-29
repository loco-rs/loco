//! `activemodel/test/cases/error_test.rb`: 28 manifest rows.
//!
//! An error of loco-orm holds no record, so `error.base` has no counterpart (L42).

use crate::support::{details, error, options, sym};
use loco_orm::error::{ErrorFilter, ErrorKind, ValidationError, ValidationErrors};
use loco_orm::locale::{with_locale_sync, Locales};
use loco_orm::messages::Messages;
use loco_orm_conformance::oracle::{check_pair_equal, unchecked, Dialect as OracleDialect};
use loco_orm_conformance::prelude::*;

#[model(primary_key = none)]
struct Person {
    name: Option<String>,
    title: Option<String>,
    mineral: Option<String>,
    foo: Option<String>,
}

#[model(primary_key = none)]
struct Manager {
    name: Option<String>,
}

/// `Person.human_attribute_name(attr)` is `attr` in the Ruby test.
fn names() -> Messages {
    ["name", "foo.base"]
        .into_iter()
        .fold(Messages::new(), |m, name| {
            m.attribute_name_at::<Person>(name, name)
        })
}

/// The message `error` has under `catalog`.
fn message_in<M: Model>(catalog: &Messages, error: &ValidationError) -> String {
    let mut errors = ValidationErrors::new();
    errors.push(error.clone());
    catalog.translate::<M>(&errors).first().unwrap().message()
}

/// `ActiveModel::Error.new(Person.new, :mineral, :not_enough, count: 2)`.
fn not_enough() -> ValidationError {
    ValidationError::new(Person::mineral, ErrorKind::Named("not_enough")).with_option("count", 2)
}

fn mineral() -> ErrorFilter {
    ErrorFilter::on(Person::mineral)
}

#[tokio::test]
async fn am__error__test_initialize() {
    let _cx = Cx::active_model().await;
    if known_gap(OracleDialect::current(), "error-holds-no-record") {
        return;
    }
    let error =
        ValidationError::new(Person::name, ErrorKind::Named("too_long")).with_option("foo", "bar");
    unchecked("L42", &["assert_equal"], "an error holds no record");
    check("L43", &Sym::new(error.attribute()));
    check("L44", &Sym::new(error.kind().code()));
    check("L45", &options(error.options(), &["foo"]));
}

#[tokio::test]
async fn am__error__test_initialize_without_type() {
    let _cx = Cx::active_model().await;
    let error = ValidationError::new(Person::name, ErrorKind::default());
    check("L50", &Sym::new(error.kind().code()));
    check("L51", &options(error.options(), &[]));
}

#[tokio::test]
async fn am__error__test_initialize_without_type_but_with_options() {
    let _cx = Cx::active_model().await;
    let error = ValidationError::new(Person::name, ErrorKind::default()).with_message("bar");
    check("L57", &options(error.options(), &[]));
}

#[tokio::test]
async fn am__error__test_match_handles_mixed_condition() {
    let _cx = Cx::active_model().await;
    let subject = not_enough();
    check("L64", &subject.matches(&mineral().code("too_coarse")));
    check("L65", &subject.matches(&mineral().code("not_enough")));
    check(
        "L66",
        &subject.matches(&mineral().code("not_enough").option("count", 2)),
    );
    check(
        "L67",
        &subject.matches(&mineral().code("not_enough").option("count", 1)),
    );
}

#[tokio::test]
async fn am__error__test_match_handles_attribute_match() {
    let _cx = Cx::active_model().await;
    let subject = not_enough();
    check("L72", &subject.matches(&ErrorFilter::on(Person::foo)));
    check("L73", &subject.matches(&mineral()));
}

#[tokio::test]
async fn am__error__test_match_handles_error_type_match() {
    let _cx = Cx::active_model().await;
    let subject = not_enough();
    check("L78", &subject.matches(&mineral().code("too_coarse")));
    check("L79", &subject.matches(&mineral().code("not_enough")));
}

#[tokio::test]
async fn am__error__test_match_handles_extra_options_match() {
    let _cx = Cx::active_model().await;
    let subject = not_enough();
    check(
        "L84",
        &subject.matches(&mineral().code("not_enough").option("count", 1)),
    );
    check(
        "L85",
        &subject.matches(&mineral().code("not_enough").option("count", 2)),
    );
}

#[tokio::test]
async fn am__error__test_message_with_type_as_a_symbol() {
    let _cx = Cx::active_model().await;
    check(
        "L92",
        &ValidationError::new(Person::name, ErrorKind::Blank).message(),
    );
}

#[tokio::test]
async fn am__error__test_message_with_custom_interpolation() {
    let _cx = Cx::active_model().await;
    let subject = ValidationError::new(Person::name, ErrorKind::Inclusion)
        .with_message("custom message %{value}")
        .with_option("value", "name");
    check("L97", &subject.message());
}

#[tokio::test]
async fn am__error__test_message_returns_plural_interpolation() {
    let _cx = Cx::active_model().await;
    check(
        "L102",
        &ValidationError::new(Person::name, ErrorKind::TooLong { count: 10 }).message(),
    );
}

#[tokio::test]
async fn am__error__test_message_returns_singular_interpolation() {
    let _cx = Cx::active_model().await;
    check(
        "L107",
        &ValidationError::new(Person::name, ErrorKind::TooLong { count: 1 }).message(),
    );
}

#[tokio::test]
async fn am__error__test_message_returns_count_interpolation() {
    let _cx = Cx::active_model().await;
    let subject = ValidationError::new(Person::name, ErrorKind::TooLong { count: 10 })
        .with_message("custom message %{count}");
    check("L112", &subject.message());
}

#[tokio::test]
async fn am__error__test_message_handles_lambda_in_messages_and_option_values_and_i18n_interpolation(
) {
    // The ORM takes a message, not a Proc: the port calls both, and that Rails hands the message's one the
    // record and the options is not checked (D6281).
    let _cx = Cx::active_model().await;
    // The lambdas are called by the caller.
    let baz = || "baz";
    let message = |bar: &str| format!("%{{attribute}} %{{foo}} {bar} %{{baz}}");
    let subject = ValidationError::new(Person::name, ErrorKind::Invalid)
        .with_option("foo", "foo")
        .with_option("bar", "bar")
        .with_option("baz", baz())
        .with_message(message("bar"));
    check("L124", &message_in::<Person>(&names(), &subject));
}

#[tokio::test]
async fn am__error__test_generate_message_works_without_i18n_scope() {
    let _cx = Cx::active_model().await;
    unchecked(
        "L130",
        &["refute_respond_to"],
        "a Rust type has no `respond_to?`; `Person` declares no scope of its own",
    );
    check(
        "L131",
        &ValidationError::new(Person::name, ErrorKind::Blank).message(),
    );
}

#[tokio::test]
async fn am__error__test_message_with_type_as_custom_message() {
    let _cx = Cx::active_model().await;
    let error =
        ValidationError::new(Person::name, ErrorKind::default()).with_message("cannot be blank");
    check("L138", &error.message());
}

#[tokio::test]
async fn am__error__test_message_with_options_message_as_custom_message() {
    let _cx = Cx::active_model().await;
    let error =
        ValidationError::new(Person::name, ErrorKind::Blank).with_message("cannot be blank");
    check("L143", &error.message());
}

#[tokio::test]
async fn am__error__test_message_renders_lazily_using_current_locale() {
    let _cx = Cx::active_model().await;
    let locales = Locales::new().locale("en", names()).locale(
        "pl",
        names().message(&ErrorKind::Invalid, "jest nieprawidłowe"),
    );
    let error = with_locale_sync("en", || {
        ValidationError::new(Person::name, ErrorKind::Invalid)
    });
    with_locale_sync("pl", || {
        check(
            "L153",
            &message_in::<Person>(&locales.current_messages().unwrap(), &error),
        );
    });
}

#[tokio::test]
async fn am__error__test_message_with_type_as_a_symbol_and_indexed_attribute_can_lookup_without_index_in_attribute_key(
) {
    let _cx = Cx::active_model().await;
    let presence = ErrorKind::Named("presence");
    let catalog = Messages::new().attribute_message_at::<Manager>(
        "reports.name",
        &presence,
        "must be present",
    );
    let error = ValidationError::named("reports[123].name", presence);
    check("L163", &message_in::<Manager>(&catalog, &error));
}

#[tokio::test]
async fn am__error__test_message_uses_current_locale() {
    let _cx = Cx::active_model().await;
    let inadequate = ErrorKind::Named("inadequate");
    let catalog = names().message(&inadequate, "Inadequate %{attribute} found!");
    check(
        "L169",
        &message_in::<Person>(&catalog, &ValidationError::new(Person::name, inadequate)),
    );
}

#[tokio::test]
async fn am__error__test_full_message_returns_the_given_message_when_attribute_is_base() {
    let _cx = Cx::active_model().await;
    let error =
        ValidationError::named("base", ErrorKind::default()).with_message("press the button");
    check("L176", &error.full_message());
}

#[tokio::test]
async fn am__error__test_full_message_returns_the_given_message_with_the_attribute_name_included() {
    let _cx = Cx::active_model().await;
    let error = ValidationError::new(Person::name, ErrorKind::Blank);
    check(
        "L181",
        &names().full_message(Person::name, &error.message()),
    );
}

#[tokio::test]
async fn am__error__test_full_message_uses_default_format() {
    let _cx = Cx::active_model().await;
    // A locale whose catalog gives no format.
    let locales = Locales::new()
        .locale("en", names().format("%{attribute}: %{message}"))
        .locale("unknown", names());
    let error =
        ValidationError::new(Person::name, ErrorKind::default()).with_message("can't be blank");
    with_locale_sync("unknown", || {
        let catalog = locales.current_messages().unwrap();
        check(
            "L189",
            &catalog.full_message(Person::name, &error.message()),
        );
    });
}

#[tokio::test]
async fn am__error__test_equality_by_base_attribute_type_and_options() {
    let _cx = Cx::active_model().await;
    let make =
        || ValidationError::new(Person::name, ErrorKind::default()).with_option("foo", "bar");
    let (e1, e2) = (make(), make());
    check("L200", &error::<Person>(&e2, &names(), &["foo"]));
    check_pair_equal("L200#0", &e1, &e2);
}

#[tokio::test]
async fn am__error__test_inequality() {
    let _cx = Cx::active_model().await;
    unchecked(
        "L210",
        &["assert"],
        "an error holds no record: the errors of two records are equal here",
    );
    let of = |error: ValidationError, foo: &str| error.with_option("foo", foo);
    let invalid = || ValidationError::new(Person::name, ErrorKind::default());
    let error = of(invalid(), "bar");
    check("L207", &(error != of(invalid(), "baz")));
    check("L208", &(error != invalid()));
    check(
        "L209",
        &(error
            != of(
                ValidationError::new(Person::title, ErrorKind::default()),
                "bar",
            )),
    );
}

#[tokio::test]
async fn am__error__test_full_message_returns_the_given_message_when_the_attribute_contains_base() {
    let _cx = Cx::active_model().await;
    let error =
        ValidationError::named("foo.base", ErrorKind::Custom).with_message("press the button");
    check(
        "L222",
        &names().full_message_at::<Person>(error.attribute(), &error.message()),
    );
}

#[tokio::test]
async fn am__error__test_details_which_ignores_callback_and_message_options() {
    let _cx = Cx::active_model().await;
    let error = ValidationError::new(Person::name, ErrorKind::Named("too_short"))
        .with_option("foo", "bar")
        .with_option("if", "foo")
        .with_option("unless", "bar")
        .with_option("on", "baz")
        .with_option("allow_nil", false)
        .with_option("allow_blank", false)
        .with_option("strict", true)
        .with_message("message");
    check("L243", &details(error.kind(), error.details(), &["foo"]));
}

#[tokio::test]
async fn am__error__test_details_which_has_no_raw_type() {
    let _cx = Cx::active_model().await;
    let error = ValidationError::new(Person::name, ErrorKind::default()).with_option("foo", "bar");
    check("L253", &details(error.kind(), error.details(), &["foo"]));
}
