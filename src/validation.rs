//! Validation errors, in the shape Loco renders them.
//!
//! [`ModelValidationErrors`] is what a failed validation looks like in a `422`
//! response: a map of field name to the rules that failed. It is built from a
//! [`validator::ValidationErrors`] (request parameters validated with
//! `#[derive(Validate)]`, see the [`Valid`](crate::controller::extractor::valid::Valid) extractor) and, with the
//! database driver feature, from a loco-orm model's own validation errors, so
//! `model.save(&db).await?` in a handler answers `422` with the same body.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use validator::ValidationErrors;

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
        let mut map: BTreeMap<String, Vec<ValidationError>> = BTreeMap::new();
        for (field, errs) in &value.field_errors() {
            let mut list: Vec<ValidationError> = Vec::with_capacity(errs.len());
            for err in *errs {
                let mut params: HashMap<String, serde_json::Value> = HashMap::new();
                for (k, v) in &err.params {
                    params.insert(k.to_string(), v.clone());
                }
                list.push(ValidationError {
                    code: err.code.to_string(),
                    message: err.message.as_ref().map(std::string::ToString::to_string),
                    params,
                });
            }
            map.insert((*field).to_string(), list);
        }
        Self { errors: map }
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
    /// its `code` when it has none. Errors that belong to no single field are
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
                    .map(|e| e.message.clone().unwrap_or_else(|| e.code.clone())),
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

/// A `validator` custom rule: fails a string that is empty or only whitespace
/// ("can't be blank", as Rails' `presence: true`). `length(min = 1)` accepts
/// `"   "`.
///
/// ```rust,ignore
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
