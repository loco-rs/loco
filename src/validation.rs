//! Validation errors, in the shape Loco renders them.
//!
//! [`ModelValidationErrors`] is what a failed validation looks like in a `422`
//! response: a map of field name to the rules that failed. It is built from a
//! [`validator::ValidationErrors`] (request parameters validated with
//! `#[derive(Validate)]`, see the [`Valid`](crate::controller::extractor::valid::Valid) extractor) and, with the
//! database driver feature, from a loco-orm model's own validation errors, so
//! `model.save(&db).await?` in a handler answers `422` with the same body.

use serde::{Deserialize, Serialize};
use std::{
    borrow::Cow,
    collections::{BTreeMap, HashMap},
};
use validator::{ValidationErrors, ValidationErrorsKind};

/// One failed rule on one field: its code, an optional message and the rule's
/// parameters. Rendered in the `422` body of a failed validation.
#[derive(Debug, PartialEq, Eq, Clone, Serialize, Deserialize)]
pub struct ValidationError {
    pub code: String,
    pub message: Option<String>,
    #[serde(skip_serializing_if = "HashMap::is_empty")]
    pub params: HashMap<String, serde_json::Value>,
}

#[derive(Debug, thiserror::Error, Serialize, Deserialize, Clone, PartialEq, Eq)]
#[error("Model validation failed")]
pub struct ModelValidationErrors {
    pub errors: BTreeMap<String, Vec<ValidationError>>,
}

impl From<ValidationErrors> for ModelValidationErrors {
    fn from(value: ValidationErrors) -> Self {
        let mut errors = BTreeMap::new();
        collect("", value, &mut errors);
        Self { errors }
    }
}

/// The failures of `value` by field; those of a `#[validate(nested)]` field
/// under `address.street` or `lines[0].quantity`.
fn collect(
    parent: &str,
    value: ValidationErrors,
    into: &mut BTreeMap<String, Vec<ValidationError>>,
) {
    // Moved: `params` holds the whole refused input.
    for (field, kind) in value.into_errors() {
        let name = format!("{parent}{field}");
        match kind {
            ValidationErrorsKind::Field(errors) => {
                let errors = errors.into_iter().map(|err| ValidationError {
                    code: err.code.into_owned(),
                    message: err.message.map(Cow::into_owned),
                    params: err
                        .params
                        .into_iter()
                        .map(|(name, value)| (name.into_owned(), value))
                        .collect(),
                });
                into.entry(name).or_default().extend(errors);
            }
            ValidationErrorsKind::Struct(nested) => collect(&format!("{name}."), *nested, into),
            ValidationErrorsKind::List(items) => {
                for (index, nested) in items {
                    collect(&format!("{name}[{index}]."), *nested, into);
                }
            }
        }
    }
}

/// loco-orm's validation failures as the response body's shape: per field, one entry per
/// failure with a `code` (Rails' error type, `blank`, `taken`, `too_short`, ...) and its
/// `message`.
#[cfg(loco_db)]
impl From<&loco_orm::error::ValidationErrors> for ModelValidationErrors {
    fn from(value: &loco_orm::error::ValidationErrors) -> Self {
        let mut map: BTreeMap<String, Vec<ValidationError>> = BTreeMap::new();
        for (field, kind, message) in value.details() {
            map.entry(field.to_string())
                .or_default()
                .push(ValidationError {
                    code: kind.code().to_string(),
                    message: Some(message.to_string()),
                    params: HashMap::new(),
                });
        }
        Self { errors: map }
    }
}

#[cfg(loco_db)]
impl From<loco_orm::error::ValidationErrors> for ModelValidationErrors {
    fn from(value: loco_orm::error::ValidationErrors) -> Self {
        Self::from(&value)
    }
}

/// The key the `validator` crate files struct-level (`#[validate(schema(..))]`)
/// errors under.
const STRUCT_LEVEL_KEY: &str = "__all__";

/// The key [`ModelValidationErrors::messages`] reports errors that belong to
/// no single field under (Rails' `errors[:base]`).
pub const BASE_FIELD: &str = "base";

impl ModelValidationErrors {
    /// The errors as display strings, per field: each error's `message`, or
    /// Rails' words for a rule of the `validator` crate that has none ("is too
    /// short (minimum is 3 characters)"), or else its `code`. Errors that belong to no single field are
    /// under [`BASE_FIELD`].
    ///
    /// This is the one wording of a validation failure: the `422` JSON body
    /// and the errors flashed for an HTML form are both built from it.
    #[must_use]
    pub fn messages(&self) -> BTreeMap<String, Vec<String>> {
        let mut out: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for (field, list) in &self.errors {
            let field = if field == STRUCT_LEVEL_KEY {
                BASE_FIELD
            } else {
                field.as_str()
            };
            out.entry(field.to_string()).or_default().extend(
                list.iter()
                    .map(|e| e.message.clone().unwrap_or_else(|| wording(e))),
            );
        }
        out
    }

    /// `true` when no rule failed.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.errors.is_empty()
    }
}

/// The messages of loco-orm's validation errors as [`ModelValidationErrors::messages`]
/// has them, written into a response body as they are read.
#[cfg(loco_db)]
pub(crate) struct Messages<'a>(pub(crate) &'a loco_orm::error::ValidationErrors);

#[cfg(loco_db)]
impl<'a> Messages<'a> {
    /// Each field, as the body names it, with a message.
    fn entries(&self) -> impl Iterator<Item = (&'a str, &'a str)> + use<'a> {
        self.0.details().map(|(field, _, message)| {
            let field = if field == STRUCT_LEVEL_KEY {
                BASE_FIELD
            } else {
                field
            };
            (field, message)
        })
    }
}

#[cfg(loco_db)]
impl Serialize for Messages<'_> {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        // Most refused writes have one wrong field: nothing to sort.
        if let Some((only, _)) = self.entries().next()
            && self.entries().all(|(field, _)| field == only)
        {
            return serializer.collect_map([(only, Words(|| self.entries()))]);
        }
        let mut entries: Vec<_> = self.entries().collect();
        entries.sort_by_key(|(field, _)| *field);
        serializer.collect_map(
            entries
                .chunk_by(|(one, _), (other, _)| one == other)
                .map(|field| (field[0].0, Words(|| field.iter().copied()))),
        )
    }
}

/// The messages of one field, as a list.
#[cfg(loco_db)]
struct Words<F>(F);

#[cfg(loco_db)]
impl<'a, F, I> Serialize for Words<F>
where
    F: Fn() -> I,
    I: Iterator<Item = (&'a str, &'a str)>,
{
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_seq((self.0)().map(|(_, message)| message))
    }
}

/// What Rails says about a failed rule that has no message of its own. A code
/// that is not a rule of the `validator` crate is shown as it is.
fn wording(error: &ValidationError) -> String {
    use serde_json::Value;
    let param = |name: &str| error.params.get(name);
    match error.code.as_str() {
        "required" => "can't be blank".to_string(),
        "must_match" => "doesn't match".to_string(),
        "email"
        | "url"
        | "regex"
        | "credit_card"
        | "contains"
        | "does_not_contain"
        | "non_control_character" => "is invalid".to_string(),
        "length" => {
            let (size, unit) = match param("value") {
                Some(Value::String(text)) => (text.chars().count() as u64, "character"),
                Some(Value::Array(items)) => (items.len() as u64, "item"),
                Some(Value::Object(items)) => (items.len() as u64, "item"),
                _ => return "is the wrong length".to_string(),
            };
            let limit = |name| param(name).and_then(Value::as_u64);
            let count = |n: u64| format!("{n} {unit}{}", if n == 1 { "" } else { "s" });
            match (limit("equal"), limit("min"), limit("max")) {
                (Some(n), _, _) => format!("is the wrong length (should be {})", count(n)),
                (_, Some(n), _) if size < n => {
                    format!("is too short (minimum is {})", count(n))
                }
                (_, _, Some(n)) if size > n => format!("is too long (maximum is {})", count(n)),
                _ => "is the wrong length".to_string(),
            }
        }
        "range" => {
            type Fails = fn(&f64, &f64) -> bool;
            let number = |name| param(name).and_then(Value::as_f64);
            let value = number("value");
            let rules: [(&str, Fails, &str); 4] = [
                ("min", f64::lt, "greater than or equal to"),
                ("exclusive_min", f64::le, "greater than"),
                ("max", f64::gt, "less than or equal to"),
                ("exclusive_max", f64::ge, "less than"),
            ];
            rules
                .iter()
                .find_map(|(name, fails, words)| {
                    let (limit, value) = (number(name)?, value?);
                    fails(&value, &limit)
                        .then(|| param(name).map(|n| format!("must be {words} {n}")))?
                })
                .unwrap_or_else(|| "is not in the allowed range".to_string())
        }
        code => code.to_string(),
    }
}

/// A `validator` custom rule: fails a string that is empty or only whitespace
/// ("can't be blank", as Rails' `presence: true`). `length(min = 1)` accepts
/// `"   "`.
///
/// ```rust,no_run
/// use loco_rs::prelude::*;
/// use serde::Deserialize;
///
/// #[derive(Deserialize, Validate)]
/// struct CreatePost {
///     #[validate(custom(function = "loco_rs::validation::not_blank"))]
///     title: String,
/// }
/// ```
///
/// # Errors
///
/// A [`validator::ValidationError`] with code `not_blank` and the message
/// "can't be blank".
pub fn not_blank(value: &str) -> Result<(), validator::ValidationError> {
    if value.trim().is_empty() {
        let mut error = validator::ValidationError::new("not_blank");
        error.message = Some("can't be blank".into());
        return Err(error);
    }
    Ok(())
}

/// A type that can be validated with a normalized error type.
///
/// Every `validator::Validate` type implements it through a blanket impl, so
/// derive `Validate` (with `#[validate(...)]` rules on its fields) rather than
/// implementing this by hand. No `on_unimplemented` message is attached: with
/// a blanket impl rustc reports the unmet `Validate` bound instead.
pub trait ValidatorTrait {
    /// Perform validation and return a normalized error type
    ///
    /// # Errors
    ///
    /// Returns `ModelValidationErrors` when validation fails.
    fn validate(&self) -> Result<(), ModelValidationErrors>;
}

/// Adapter: allow using the `validator` crate seamlessly
impl<T: validator::Validate> ValidatorTrait for T {
    fn validate(&self) -> Result<(), ModelValidationErrors> {
        validator::Validate::validate(self).map_err(ModelValidationErrors::from)
    }
}

/// Implement `Validatable` for a model or params struct when you want it to
/// have a `validate()` function backed by the `validator` crate.
#[diagnostic::on_unimplemented(
    message = "`{Self}` does not implement `Validatable`",
    label = "this type must implement `Validatable`",
    note = "derive `Validate` on a params struct and implement `fn validator(&self) -> Box<dyn validator::Validate>` returning `Box::new(Validator {{ .. }})`"
)]
pub trait Validatable {
    /// Perform validation
    ///
    /// # Errors
    ///
    /// This function will return an error if there are validation errors
    fn validate(&self) -> Result<(), ModelValidationErrors> {
        let v = self.validator();
        validator::Validate::validate(&*v).map_err(ModelValidationErrors::from)
    }
    fn validator(&self) -> Box<dyn validator::Validate>;
}

#[cfg(test)]
mod tests {

    use rstest::rstest;
    use serde::Deserialize;
    use validator::Validate;

    #[cfg(loco_db)]
    #[test]
    fn a_refused_write_lists_its_messages_by_field() {
        let written = |failures: &[(&str, &str)]| {
            let mut errors = loco_orm::error::ValidationErrors::new();
            for (field, message) in failures {
                errors.add_base(*field, *message);
            }
            let body = serde_json::to_string(&Messages(&errors)).unwrap();
            let messages = ModelValidationErrors::from(&errors).messages();
            assert_eq!(body, serde_json::to_string(&messages).unwrap());
            body
        };
        assert_eq!(written(&[]), "{}");
        assert_eq!(
            written(&[("title", "is short"), ("title", "is \"odd\"")]),
            r#"{"title":["is short","is \"odd\""]}"#
        );
        let mut one = loco_orm::error::ValidationErrors::new();
        one.add_base("title", "is short");
        let mut body = Vec::with_capacity(256);
        let counted = allocation_counter::measure(|| {
            serde_json::to_writer(&mut body, &Messages(&one)).unwrap();
        });
        assert_eq!(counted.count_total, 0);
        assert_eq!(
            written(&[
                ("title", "one"),
                (STRUCT_LEVEL_KEY, "two"),
                ("body", "three"),
                (BASE_FIELD, "four"),
                ("title", "five"),
            ]),
            r#"{"base":["two","four"],"body":["three"],"title":["one","five"]}"#
        );
    }

    #[test]
    fn not_blank_rejects_empty_and_whitespace() {
        assert!(not_blank("").is_err());
        assert!(not_blank("  \t\n").is_err());
        assert!(not_blank(" a ").is_ok());
        let err = not_blank(" ").unwrap_err();
        assert_eq!(err.code, "not_blank");
        assert_eq!(err.message.as_deref(), Some("can't be blank"));
    }

    use super::*;

    #[derive(Debug, Deserialize, Validate)]
    pub struct TestValidator {
        #[validate(length(min = 4, message = "Invalid min characters long."))]
        pub name: String,
    }

    #[test]
    fn the_refused_input_is_moved_not_copied() {
        let converted = |len: usize| {
            let mut errors = validator::ValidationErrors::new();
            let mut error = validator::ValidationError::new("length");
            error.add_param("value".into(), &"x".repeat(len));
            errors.add("name", error);
            allocation_counter::measure(|| {
                let errors = ModelValidationErrors::from(errors);
                assert_eq!(errors.errors["name"][0].params.len(), 1);
            })
            .bytes_total
        };
        assert_eq!(converted(1), converted(100_000));
    }

    // Custom validator example without the `validator` crate
    #[derive(Debug, Deserialize)]
    pub struct CustomValidator {
        pub name: String,
    }

    impl ValidatorTrait for CustomValidator {
        fn validate(&self) -> Result<(), ModelValidationErrors> {
            if self.name.len() < 4 {
                let mut errors: BTreeMap<String, Vec<ValidationError>> = BTreeMap::new();
                errors.insert(
                    "name".to_string(),
                    vec![ValidationError {
                        code: "length".to_string(),
                        message: Some("Invalid min characters long.".to_string()),
                        params: HashMap::new(),
                    }],
                );
                return Err(ModelValidationErrors { errors });
            }
            Ok(())
        }
    }

    #[test]
    fn messages_use_the_message_then_the_code_and_rename_struct_level_errors() {
        let error = |code: &str, message: Option<&str>| ValidationError {
            code: code.to_string(),
            message: message.map(str::to_string),
            params: HashMap::new(),
        };
        let errors = ModelValidationErrors {
            errors: BTreeMap::from([
                (
                    "title".to_string(),
                    vec![
                        error("length", Some("can't be blank")),
                        error("ascii", None),
                    ],
                ),
                (
                    "__all__".to_string(),
                    vec![error("dates_out_of_order", None)],
                ),
            ]),
        };
        assert_eq!(
            errors.messages(),
            BTreeMap::from([
                ("base".to_string(), vec!["dates_out_of_order".to_string()]),
                (
                    "title".to_string(),
                    vec!["can't be blank".to_string(), "ascii".to_string()]
                ),
            ])
        );
        assert!(!errors.is_empty());
    }

    #[derive(Debug, Validate)]
    struct Unworded {
        #[validate(length(min = 3, max = 5))]
        title: String,
        #[validate(length(min = 1))]
        name: String,
        #[validate(length(equal = 2))]
        code: String,
        #[validate(length(max = 1))]
        tags: Vec<String>,
        #[validate(email)]
        email: String,
        #[validate(range(min = 1, max = 5))]
        stars: i32,
        #[validate(range(exclusive_max = 2.5))]
        weight: f64,
        #[validate(must_match(other = "name"))]
        again: String,
        #[validate(required)]
        kind: Option<String>,
    }

    #[test]
    fn a_rule_without_a_message_is_worded_as_rails_words_it() {
        let data = Unworded {
            title: "abcdef".into(),
            name: String::new(),
            code: "a".into(),
            tags: vec![String::new(), String::new()],
            email: "x".into(),
            stars: 0,
            weight: 3.0,
            again: "s3cr3t".into(),
            kind: None,
        };
        let errors = ModelValidationErrors::from(Validate::validate(&data).unwrap_err());
        let messages: Vec<(String, String)> = errors
            .messages()
            .into_iter()
            .map(|(field, all)| (field, all.join("; ")))
            .collect();
        let expected = [
            ("again", "doesn't match"),
            ("code", "is the wrong length (should be 2 characters)"),
            ("email", "is invalid"),
            ("kind", "can't be blank"),
            ("name", "is too short (minimum is 1 character)"),
            ("stars", "must be greater than or equal to 1"),
            ("tags", "is too long (maximum is 1 item)"),
            ("title", "is too long (maximum is 5 characters)"),
            ("weight", "must be less than 2.5"),
        ]
        .map(|(field, text)| (field.to_string(), text.to_string()));
        assert_eq!(messages, expected);
        // The 1.x body keeps what the rule itself says.
        assert_eq!(errors.errors["email"][0].message, None);
    }

    #[test]
    fn derived_validator_errors_convert_to_model_validation_errors() {
        let data = TestValidator {
            name: "ab".to_string(),
        };
        let errors = ModelValidationErrors::from(Validate::validate(&data).unwrap_err());
        assert_eq!(
            errors.messages().get("name"),
            Some(&vec!["Invalid min characters long.".to_string()])
        );
    }

    #[rstest]
    #[case("ab")]
    #[case("abcd")]
    fn custom_validator_works(#[case] name: &str) {
        let v = CustomValidator {
            name: name.to_string(),
        };
        let res = v.validate();
        if name.len() < 4 {
            assert!(res.is_err());
        } else {
            assert!(res.is_ok());
        }
    }
}

#[cfg(test)]
mod nested_tests {
    // The derive calls `.validate()`, so `ValidatorTrait` stays out of scope.
    use super::ModelValidationErrors;
    use validator::Validate;

    #[test]
    fn the_failures_of_nested_fields_are_listed() {
        #[derive(Validate)]
        struct Line {
            #[validate(range(min = 1))]
            quantity: i32,
        }
        #[derive(Validate)]
        struct Address {
            #[validate(length(min = 1))]
            street: String,
        }
        #[derive(Validate)]
        struct Order {
            #[validate(nested)]
            address: Address,
            #[validate(nested)]
            lines: Vec<Line>,
        }
        let order = Order {
            address: Address {
                street: String::new(),
            },
            lines: vec![Line { quantity: 1 }, Line { quantity: 0 }],
        };
        let errors = ModelValidationErrors::from(order.validate().unwrap_err()).errors;
        assert_eq!(
            errors.keys().collect::<Vec<_>>(),
            ["address.street", "lines[1].quantity"]
        );
        assert_eq!(errors["address.street"][0].code, "length");
    }
}
