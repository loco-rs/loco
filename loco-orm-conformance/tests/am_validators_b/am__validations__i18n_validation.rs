//! `validations/i18n_validation_test.rb`. `I18n.backend.store_translations` is a `Messages` catalogue: a value,
//! with a method per scope.

use loco_orm::error::{ErrorKey, ErrorKind, ValidationError, ValidationErrors};
use loco_orm::messages::Messages;
use loco_orm_conformance::prelude::*;
use serde_json::{json, Value};

#[model(primary_key = none)]
struct Person {
    name: Option<String>,
}

/// The catalogue of `setup`: `ActiveModel::Error.i18n_customize_full_message = true`.
fn customized() -> Messages {
    Messages::new().customize_full_message()
}

/// `validates_length_of :title, within: 3..5`.
#[model(primary_key = none)]
struct PersonTooShort {
    #[validate(length(within = 3..=5))]
    title: Option<String>,
}

#[tokio::test]
async fn am__validations__i18n_validation__test_full_message_encoding() {
    let _cx = Cx::active_model().await;
    let messages = customized().default_message(&ErrorKind::TooShort { count: 3 }, "猫舌");
    let errors =
        messages.translate::<PersonTooShort>(&PersonTooShort::new().validate().unwrap_err());
    let translated: std::result::Result<(), _> = Err(errors.clone());
    check_errors("L35", &translated);
    check("L35", &messages.full_messages::<PersonTooShort>(&errors));
}

#[tokio::test]
async fn am__validations__i18n_validation__test_errors_full_messages_translates_human_attribute_name_for_model_attributes(
) {
    let _cx = Cx::active_model().await;
    // `human_attribute_name` returns the registered name.
    let messages = customized().attribute_name(Person::name, "Person's name");
    let mut errors = ValidationErrors::new();
    errors.add(Person::name, "not found");
    check(
        "L40",
        &(messages.human_attribute_name(Person::name) == "Person's name"),
    );
    check("L41", &messages.full_messages::<Person>(&errors));
}

#[tokio::test]
async fn am__validations__i18n_validation__test_errors_full_messages_uses_format() {
    let _cx = Cx::active_model().await;
    let messages = customized().format("Field %{attribute} %{message}");
    let mut errors = ValidationErrors::new();
    errors.add(Person::name, "empty");
    check("L48", &messages.full_messages::<Person>(&errors));
}

#[tokio::test]
async fn am__validations__i18n_validation__test_errors_full_messages_doesnt_use_attribute_format_without_config(
) {
    let _cx = Cx::active_model().await;
    let messages = Messages::new().attribute_format(Person::name, "%{message}");
    check(
        "L58",
        &messages.full_message_at::<Person>("name", "cannot be blank"),
    );
    check(
        "L59",
        &messages.full_message_at::<Person>("name_test", "cannot be blank"),
    );
}

/// The person whose error on `gender` is taken in under a nested name.
#[model(primary_key = none)]
struct Nested {
    gender: Option<String>,
}

#[tokio::test]
async fn am__validations__i18n_validation__test_errors_full_messages_on_nested_error_uses_attribute_format(
) {
    let _cx = Cx::active_model().await;
    let messages = customized().path_name::<Person>("contacts.gender", "Gender");
    let gender =
        ValidationError::new(Nested::gender, ErrorKind::Custom).with_message("can't be blank");
    let mut errors = ValidationErrors::new();
    errors.push(gender.on_named("person[0].contacts.gender"));
    check("L72", &messages.full_messages::<Person>(&errors));
}

#[tokio::test]
async fn am__validations__i18n_validation__test_errors_full_messages_uses_attribute_format() {
    let _cx = Cx::active_model().await;
    let messages = customized().attribute_format(Person::name, "%{message}");
    check(
        "L82",
        &messages.full_message_at::<Person>("name", "cannot be blank"),
    );
    check(
        "L83",
        &messages.full_message_at::<Person>("name_test", "cannot be blank"),
    );
}

#[tokio::test]
async fn am__validations__i18n_validation__test_errors_full_messages_uses_model_format() {
    let _cx = Cx::active_model().await;
    let messages = customized().model_format::<Person>("%{message}");
    check(
        "L93",
        &messages.full_message_at::<Person>("name", "cannot be blank"),
    );
    check(
        "L94",
        &messages.full_message_at::<Person>("name_test", "cannot be blank"),
    );
}

#[tokio::test]
async fn am__validations__i18n_validation__test_errors_full_messages_uses_deeply_nested_model_attributes_format(
) {
    let _cx = Cx::active_model().await;
    let messages = customized().path_format::<Person>("contacts/addresses.street", "%{message}");
    check(
        "L104",
        &messages.full_message_at::<Person>("contacts/addresses.street", "cannot be blank"),
    );
    check(
        "L105",
        &messages.full_message_at::<Person>("contacts/addresses.country", "cannot be blank"),
    );
}

#[tokio::test]
async fn am__validations__i18n_validation__test_errors_full_messages_uses_deeply_nested_model_model_format(
) {
    let _cx = Cx::active_model().await;
    let messages = customized().nested_format::<Person>("contacts/addresses", "%{message}");
    check(
        "L115",
        &messages.full_message_at::<Person>("contacts/addresses.street", "cannot be blank"),
    );
    check(
        "L116",
        &messages.full_message_at::<Person>("contacts/addresses.country", "cannot be blank"),
    );
}

#[tokio::test]
async fn am__validations__i18n_validation__test_errors_full_messages_with_indexed_deeply_nested_attributes_and_attributes_format(
) {
    let _cx = Cx::active_model().await;
    let messages = customized().path_format::<Person>("contacts/addresses.street", "%{message}");
    check(
        "L126",
        &messages.full_message_at::<Person>("contacts[0]/addresses[123].street", "cannot be blank"),
    );
    check(
        "L127",
        &messages
            .full_message_at::<Person>("contacts[0]/addresses[123].country", "cannot be blank"),
    );
}

#[tokio::test]
async fn am__validations__i18n_validation__test_errors_full_messages_with_indexed_deeply_nested_attributes_and_model_format(
) {
    let _cx = Cx::active_model().await;
    let messages = customized().nested_format::<Person>("contacts/addresses", "%{message}");
    check(
        "L137",
        &messages.full_message_at::<Person>("contacts[0]/addresses[123].street", "cannot be blank"),
    );
    check(
        "L138",
        &messages
            .full_message_at::<Person>("contacts[0]/addresses[123].country", "cannot be blank"),
    );
}

#[tokio::test]
async fn am__validations__i18n_validation__test_errors_full_messages_with_indexed_deeply_nested_attributes_and_i18n_attribute_name(
) {
    let _cx = Cx::active_model().await;
    let messages = customized().path_name::<Person>("contacts/addresses.country", "Country");
    check(
        "L149",
        &messages.full_message_at::<Person>("contacts[0]/addresses[123].street", "cannot be blank"),
    );
    check(
        "L150",
        &messages
            .full_message_at::<Person>("contacts[0]/addresses[123].country", "cannot be blank"),
    );
}

#[tokio::test]
async fn am__validations__i18n_validation__test_errors_full_messages_with_indexed_deeply_nested_attributes_without_i18n_config(
) {
    let _cx = Cx::active_model().await;
    let messages = Messages::new().path_format::<Person>("contacts/addresses.street", "%{message}");
    check(
        "L160",
        &messages.full_message_at::<Person>("contacts[0]/addresses[0].street", "cannot be blank"),
    );
    check(
        "L161",
        &messages.full_message_at::<Person>("contacts[0]/addresses[0].country", "cannot be blank"),
    );
}

#[tokio::test]
async fn am__validations__i18n_validation__test_errors_full_messages_with_i18n_attribute_name_without_i18n_config(
) {
    let _cx = Cx::active_model().await;
    let messages =
        Messages::new().path_name::<Person>("contacts[0]/addresses[0].country", "Country");
    check(
        "L172",
        &messages.full_message_at::<Person>("contacts[0]/addresses[0].street", "cannot be blank"),
    );
    check(
        "L173",
        &messages.full_message_at::<Person>("contacts[0]/addresses[0].country", "cannot be blank"),
    );
}

/// One of `COMMON_CASES`: the validation adds an error of `kind` to `attribute`, with the message
/// `generate_message` makes for it and the `options` it is called with. The trace's catalogue is empty, so
/// only a message given is recorded.
fn generates<C: Column>(
    key: &str,
    column: C,
    kind: &ErrorKind,
    message: Option<&str>,
    options: &Value,
    result: &Result<(), ValidationErrors>,
) {
    if message.is_some() {
        check_errors(key, result);
    }
    let expected = Messages::new().generate_message(column, kind, message, None);
    let errors = result.as_ref().unwrap_err();
    let added: Vec<_> = errors.details().collect();
    let given = Value::Object(errors.first().unwrap().options());
    check(
        key,
        &(added == [(column.error_key(), kind, expected.as_str())] && given == *options),
    );
}

/// `options`, and the ones the case adds.
fn merged(options: &Value, more: Value) -> Value {
    let (mut options, Value::Object(more)) = (options.clone(), more) else {
        panic!("a hash");
    };
    options.as_object_mut().unwrap().extend(more);
    options
}

/// The five `COMMON_CASES` of a rule, in the order the trace has them.
macro_rules! common_cases {
    ($line:literal, $column:ident, $kind:expr, $options:tt, $ty:ident, $value:expr, $rule:ident($($option:tt)*)) => {
        common_cases!(@case concat!("L", $line, "#0"), $column, $kind, $options, json!({ "message": "custom" }),
            $ty, $value, Some("custom"), $rule($($option)* message = "custom"));
        common_cases!(@case concat!("L", $line, "#1"), $column, $kind, $options, json!({}), $ty, $value, None,
            $rule($($option)* when = |_| true));
        common_cases!(@case concat!("L", $line, "#2"), $column, $kind, $options, json!({}), $ty, $value, None,
            $rule($($option)*));
        common_cases!(@case concat!("L", $line, "#3"), $column, $kind, $options, json!({ "format": "jpg" }),
            $ty, $value, None, $rule($($option)*), options(format = "jpg"));
        common_cases!(@case concat!("L", $line, "#4"), $column, $kind, $options, json!({}), $ty, $value, None,
            $rule($($option)* unless = |_| false));
    };
    (@case $key:expr, $column:ident, $kind:expr, $options:tt, $more:expr, $ty:ident, $value:expr, $message:expr, $($rule:tt)*) => {{
        mod case {
            use super::*;
            #[model(primary_key = none)]
            pub struct Person {
                #[validate($($rule)*)]
                title: Option<$ty>,
                #[transient]
                title_confirmation: Option<String>,
            }
            pub fn run() {
                let person = Person::new()
                    .set(Person::title, $value)
                    .set(Person::title_confirmation, "foo");
                let options = merged(&json!($options), $more);
                generates($key, Person::$column, &$kind, $message, &options, &person.validate());
            }
        }
        case::run();
    }};
}

#[tokio::test]
async fn am__validations__i18n_validation__test_validates_confirmation_of_on_generated_message_name(
) {
    let _cx = Cx::active_model().await;
    common_cases!(
        195,
        title_confirmation,
        ErrorKind::Confirmation {
            attribute: "Title".into()
        },
        { "attribute": "Title" },
        String,
        None::<String>,
        confirmation()
    );
}

#[tokio::test]
async fn am__validations__i18n_validation__test_validates_acceptance_of_on_generated_message_name()
{
    let _cx = Cx::active_model().await;
    common_cases!(
        206,
        title,
        ErrorKind::Accepted,
        {},
        bool,
        None::<bool>,
        acceptance(allow_nil = false,)
    );
}

#[tokio::test]
async fn am__validations__i18n_validation__test_validates_presence_of_on_generated_message_name() {
    let _cx = Cx::active_model().await;
    common_cases!(
        217,
        title,
        ErrorKind::Blank,
        {},
        String,
        None::<String>,
        presence()
    );
}

#[tokio::test]
async fn am__validations__i18n_validation__test_validates_length_of_for_within_on_generated_message_when_too_short_name(
) {
    let _cx = Cx::active_model().await;
    common_cases!(
        228,
        title,
        ErrorKind::TooShort { count: 3 },
        { "count": 3 },
        String,
        None::<String>,
        length(within = 3..=5,)
    );
}

#[tokio::test]
async fn am__validations__i18n_validation__test_validates_length_of_for_too_long_generated_message_name(
) {
    let _cx = Cx::active_model().await;
    common_cases!(
        240,
        title,
        ErrorKind::TooLong { count: 5 },
        { "count": 5 },
        String,
        "this title is too long",
        length(within = 3..=5,)
    );
}

#[tokio::test]
async fn am__validations__i18n_validation__test_validates_length_of_for_is_on_generated_message_name(
) {
    let _cx = Cx::active_model().await;
    common_cases!(
        251,
        title,
        ErrorKind::WrongLength { count: 5 },
        { "count": 5 },
        String,
        None::<String>,
        length(is = 5,)
    );
}

#[tokio::test]
async fn am__validations__i18n_validation__test_validates_format_of_on_generated_message_name() {
    let _cx = Cx::active_model().await;
    common_cases!(
        263,
        title,
        ErrorKind::Invalid,
        { "value": "72x" },
        String,
        "72x",
        format(with = r"\A[1-9][0-9]*\z",)
    );
}

#[tokio::test]
async fn am__validations__i18n_validation__test_validates_inclusion_of_on_generated_message_name() {
    let _cx = Cx::active_model().await;
    common_cases!(
        275,
        title,
        ErrorKind::Inclusion,
        { "value": "z" },
        String,
        "z",
        inclusion(list = ["a", "b", "c"],)
    );
}

#[tokio::test]
async fn am__validations__i18n_validation__test_validates_inclusion_of_using_within_on_generated_message_name(
) {
    let _cx = Cx::active_model().await;
    common_cases!(
        287,
        title,
        ErrorKind::Inclusion,
        { "value": "z" },
        String,
        "z",
        inclusion(within = ["a", "b", "c"],)
    );
}

#[tokio::test]
async fn am__validations__i18n_validation__test_validates_exclusion_of_generated_message_name() {
    let _cx = Cx::active_model().await;
    common_cases!(
        299,
        title,
        ErrorKind::Exclusion,
        { "value": "a" },
        String,
        "a",
        exclusion(list = ["a", "b", "c"],)
    );
}

#[tokio::test]
async fn am__validations__i18n_validation__test_validates_exclusion_of_using_within_generated_message_name(
) {
    let _cx = Cx::active_model().await;
    common_cases!(
        311,
        title,
        ErrorKind::Exclusion,
        { "value": "a" },
        String,
        "a",
        exclusion(within = ["a", "b", "c"],)
    );
}

#[tokio::test]
async fn am__validations__i18n_validation__test_validates_numericality_of_generated_message_name() {
    let _cx = Cx::active_model().await;
    common_cases!(
        323,
        title,
        ErrorKind::NotANumber {
            value: Some("a".into())
        },
        { "value": "a" },
        String,
        "a",
        numericality()
    );
}

#[tokio::test]
async fn am__validations__i18n_validation__test_validates_numericality_of_for_only_integer_on_generated_message_name(
) {
    let _cx = Cx::active_model().await;
    common_cases!(
        335,
        title,
        ErrorKind::NotAnInteger,
        { "value": "0.0" },
        String,
        "0.0",
        numericality(only_integer,)
    );
}

#[tokio::test]
async fn am__validations__i18n_validation__test_validates_numericality_of_for_odd_on_generated_message_name(
) {
    let _cx = Cx::active_model().await;
    common_cases!(
        347,
        title,
        ErrorKind::Odd,
        { "value": 0 },
        i64,
        0,
        numericality(only_integer, odd,)
    );
}

#[tokio::test]
async fn am__validations__i18n_validation__test_validates_numericality_of_for_less_than_on_generated_message_name(
) {
    let _cx = Cx::active_model().await;
    common_cases!(
        359,
        title,
        ErrorKind::LessThan {
            count: 0.to_string()
        },
        { "value": 1, "count": 0 },
        i64,
        1,
        numericality(only_integer, less_than = 0,)
    );
}

/// `set_expectations_for_validation`: the thirteen validations, in the order the trace has them. `$catalogue`
/// makes the messages from the column and the kind of the error; `$option` is merged into the rule.
macro_rules! every_validation {
    ($line:literal, $catalogue:expr $(, $option:ident($($value:tt)*))?) => {
        every_validation!(@case concat!("L", $line, "#0"), $catalogue, title, ErrorKind::Accepted, bool, None::<bool>, acceptance(allow_nil = false,) $(, $option($($value)*))?);
        every_validation!(@case concat!("L", $line, "#1"), $catalogue, title_confirmation, ErrorKind::Confirmation { attribute: "Title".into() }, String, None::<String>, confirmation() $(, $option($($value)*))?);
        every_validation!(@case concat!("L", $line, "#2"), $catalogue, title, ErrorKind::Exclusion, String, "a", exclusion(list = ["a", "b", "c"],) $(, $option($($value)*))?);
        every_validation!(@case concat!("L", $line, "#3"), $catalogue, title, ErrorKind::Invalid, String, None::<String>, format(with = r"\A[1-9][0-9]*\z",) $(, $option($($value)*))?);
        every_validation!(@case concat!("L", $line, "#4"), $catalogue, title, ErrorKind::Inclusion, String, None::<String>, inclusion(list = ["a", "b", "c"],) $(, $option($($value)*))?);
        every_validation!(@case concat!("L", $line, "#5"), $catalogue, title, ErrorKind::TooLong { count: 5 }, String, "too long", length(within = 3..=5,) $(, $option($($value)*))?);
        every_validation!(@case concat!("L", $line, "#6"), $catalogue, title, ErrorKind::TooShort { count: 3 }, String, None::<String>, length(within = 3..=5,) $(, $option($($value)*))?);
        every_validation!(@case concat!("L", $line, "#7"), $catalogue, title, ErrorKind::WrongLength { count: 5 }, String, None::<String>, length(is = 5,) $(, $option($($value)*))?);
        every_validation!(@case concat!("L", $line, "#8"), $catalogue, title, ErrorKind::LessThan { count: 0.to_string() }, i64, 1, numericality(only_integer, less_than = 0,) $(, $option($($value)*))?);
        every_validation!(@case concat!("L", $line, "#9"), $catalogue, title, ErrorKind::NotANumber { value: Some("a".into()) }, String, "a", numericality() $(, $option($($value)*))?);
        every_validation!(@case concat!("L", $line, "#10"), $catalogue, title, ErrorKind::NotAnInteger, String, "1.0", numericality(only_integer,) $(, $option($($value)*))?);
        every_validation!(@case concat!("L", $line, "#11"), $catalogue, title, ErrorKind::Odd, i64, 0, numericality(only_integer, odd,) $(, $option($($value)*))?);
        every_validation!(@case concat!("L", $line, "#12"), $catalogue, title, ErrorKind::Blank, String, None::<String>, presence() $(, $option($($value)*))?);
    };
    (@case $key:expr, $catalogue:expr, $column:ident, $kind:expr, $ty:ident, $given:expr, $($rule:tt)*) => {{
        mod case {
            use super::*;
            #[model(primary_key = none)]
            pub struct Person {
                #[validate($($rule)*)]
                title: Option<$ty>,
                #[transient]
                title_confirmation: Option<String>,
            }
            pub fn run() {
                let person = Person::new()
                    .set(Person::title, $given)
                    .set(Person::title_confirmation, "foo");
                let messages: Messages = $catalogue(Person::$column, &$kind);
                let errors = messages.translate::<Person>(&person.validate().unwrap_err());
                let translated: std::result::Result<(), _> = Err(errors.clone());
                check_errors($key, &translated);
                check($key, &errors.on(Person::$column).to_vec());
            }
        }
        case::run();
    }};
}

/// Both the attribute's own message and the global one.
fn attribute_and_global<C: Column>(column: C, kind: &ErrorKind, text: &str) -> Messages {
    customized()
        .attribute_message(column, kind, text)
        .default_message(kind, "global message")
}

#[tokio::test]
async fn am__validations__i18n_validation__test_validation_finds_custom_model_key_translation_when_error_type(
) {
    let _cx = Cx::active_model().await;
    every_validation!(380, |c, k| attribute_and_global(c, k, "custom message"));
}

#[tokio::test]
async fn am__validations__i18n_validation__test_validation_finds_custom_model_key_translation_with_interpolation_when_error_type(
) {
    let _cx = Cx::active_model().await;
    every_validation!(
        389,
        |c, k| attribute_and_global(c, k, "custom message with %{extra}"),
        options(extra = "extra information")
    );
}

#[tokio::test]
async fn am__validations__i18n_validation__test_validation_finds_global_default_key_translation_when_error_type(
) {
    let _cx = Cx::active_model().await;
    every_validation!(397, |_, k| customized()
        .default_message(k, "global message"));
}

/// `validates_presence_of :title, message: :custom_error`.
#[model(primary_key = none)]
struct PersonMessageKey {
    #[validate(presence(message_key = custom_error))]
    title: Option<String>,
}

const CUSTOM_ERROR: ErrorKind = ErrorKind::Named("custom_error");

fn custom_error(key: &str, messages: &Messages) {
    let person = PersonMessageKey::new()
        .set(PersonMessageKey::title, None::<String>)
        .validate();
    let errors = messages.translate::<PersonMessageKey>(&person.unwrap_err());
    let translated: std::result::Result<(), _> = Err(errors.clone());
    check_errors(key, &translated);
    check(key, &errors.on(PersonMessageKey::title).to_vec());
}

#[tokio::test]
async fn am__validations__i18n_validation__test_validations_with_message_symbol_must_translate() {
    let _cx = Cx::active_model().await;
    custom_error(
        "L465",
        &customized().default_message(&CUSTOM_ERROR, "I am a custom error"),
    );
}

#[tokio::test]
async fn am__validations__i18n_validation__test_validates_with_message_symbol_must_translate_per_attribute(
) {
    let _cx = Cx::active_model().await;
    custom_error(
        "L473",
        &customized().attribute_message(
            PersonMessageKey::title,
            &CUSTOM_ERROR,
            "I am a custom error",
        ),
    );
}

#[tokio::test]
async fn am__validations__i18n_validation__test_validates_with_message_symbol_must_translate_per_model(
) {
    let _cx = Cx::active_model().await;
    custom_error(
        "L481",
        &customized().model_message::<PersonMessageKey>(&CUSTOM_ERROR, "I am a custom error"),
    );
}

#[model(primary_key = none)]
struct PersonMessage {
    #[validate(presence(message = "I am a custom error"))]
    title: Option<String>,
}

#[tokio::test]
async fn am__validations__i18n_validation__test_validates_with_message_string() {
    let _cx = Cx::active_model().await;
    let person = PersonMessage::new()
        .set(PersonMessage::title, None::<String>)
        .validate();
    check_errors("L488", &person);
    check(
        "L488",
        &person.unwrap_err().on(PersonMessage::title).to_vec(),
    );
}
