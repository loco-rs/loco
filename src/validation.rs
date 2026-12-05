//! This module provides utility functions for handling validation errors for
//! structs. It useful if you want to validate model before insert to Database.
//!
//! # Example:
//!
//! In the following example you can see how you can validate a user model
//! ```rust,ignore
//! use loco_rs::prelude::*;
//! pub use myapp::_entities::users::ActiveModel;
//!
//! // Validation structure
//! #[derive(Debug, Validate, Deserialize)]
//! pub struct Validator {
//!     #[validate(length(min = 2, message = "Name must be at least 2 characters long."))]
//!     pub name: String,
//! }
//!
//! impl Validatable for ActiveModel {
//!   fn validator(&self) -> Box<dyn Validate> {
//!     Box::new(Validator {
//!         name: self.name.as_ref().to_owned(),
//!     })
//!   }
//! }
//!
//! /// Override `before_save` function and run validation to make sure that we insert valid data.
//! #[async_trait::async_trait]
//! impl ActiveModelBehavior for ActiveModel {
//!     async fn before_save<C>(self, _db: &C, insert: bool) -> Result<Self, DbErr>
//!     where
//!         C: ConnectionTrait,
//!     {
//!         {
//!             self.validate()?;
//!             Ok(self)
//!         }
//!     }
//! }
//! ```

#[cfg(feature = "with-db")]
use sea_orm::DbErr;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use validator::ValidationErrors;

// this is a line-serialization type. it is used as an intermediate format
// to hold validation error data when we transform from
// validation::ValidationErrors to DbErr and encode all information in json.
#[derive(Debug, Deserialize, Serialize)]
#[allow(clippy::module_name_repetitions)]
pub struct ModelValidationMessage {
    pub code: String,
    pub message: Option<String>,
}

/// `DbErr` conversion hack
///
/// Convert `ModelValidationErrors` (pretty) into a `DbErr` (ugly) for database
/// handling.
///
/// Because `DbErr` is used in model hooks and we implement the hooks
/// in the trait, we MUST use `DbErr`, so we need to "hide" a _representation_
/// of the error in `DbErr::Custom`, so that it can be unpacked later down the
/// stream, in the central error response handler.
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
#[cfg(loco_orm_db)]
impl From<&loco_orm::error::ValidationErrors> for ModelValidationErrors {
    fn from(value: &loco_orm::error::ValidationErrors) -> Self {
        let mut map: BTreeMap<String, Vec<ValidationError>> = BTreeMap::new();
        for (field, message) in value.iter() {
            map.entry(field.to_string())
                .or_default()
                .push(ValidationError {
                    code: orm_error_code(message).to_string(),
                    message: Some(message.to_string()),
                    params: HashMap::new(),
                });
        }
        Self { errors: map }
    }
}

#[cfg(loco_orm_db)]
impl From<loco_orm::error::ValidationErrors> for ModelValidationErrors {
    fn from(value: loco_orm::error::ValidationErrors) -> Self {
        Self::from(&value)
    }
}

// TODO(W6, batch 7): loco-orm will expose a typed error kind per validation failure; then this
// message-text guess goes and the `code` is the kind's label (friction A1 in coord/w6-friction.md).
/// The Rails error type behind one of loco-orm's default messages. The ORM keeps the
/// kind private (friction W6A-1), so it is read back from the message; a message of the
/// app's own is `invalid`.
#[cfg(loco_orm_db)]
fn orm_error_code(message: &str) -> &'static str {
    const KINDS: [(&str, &str); 10] = [
        ("can't be blank", "blank"),
        ("must be blank", "present"),
        ("has already been taken", "taken"),
        ("is too short", "too_short"),
        ("is too long", "too_long"),
        ("is the wrong length", "wrong_length"),
        (
            "must be greater than or equal to",
            "greater_than_or_equal_to",
        ),
        ("must be less than or equal to", "less_than_or_equal_to"),
        ("is not included in the list", "inclusion"),
        ("is reserved", "exclusion"),
    ];
    KINDS
        .iter()
        .find(|(prefix, _)| message.starts_with(prefix))
        .map_or("invalid", |(_, code)| code)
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

#[cfg(feature = "with-db")]
impl From<ModelValidationErrors> for DbErr {
    fn from(errors: ModelValidationErrors) -> Self {
        into_db_error(&errors)
    }
}

#[cfg(feature = "with-db")]
#[must_use]
pub fn into_db_error(errors: &ModelValidationErrors) -> sea_orm::DbErr {
    let compact: BTreeMap<String, Vec<ModelValidationMessage>> = errors
        .errors
        .iter()
        .map(|(field, list)| {
            let flat: Vec<ModelValidationMessage> = list
                .iter()
                .map(|e| ModelValidationMessage {
                    code: e.code.clone(),
                    message: e.message.clone(),
                })
                .collect();
            (field.clone(), flat)
        })
        .collect();

    match serde_json::to_string(&compact) {
        Ok(s) => sea_orm::DbErr::Custom(s),
        Err(err) => sea_orm::DbErr::Custom(format!(
            "[before_save] could not parse validation errors. err: {err}"
        )),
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

/// Implement `Validatable` for `ActiveModel` when you want it to have a
/// `validate()` function.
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

    use insta::assert_debug_snapshot;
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

    #[cfg(feature = "with-db")]
    #[rstest]
    #[case("foo")]
    #[case("foo-bar")]
    fn can_validate_into_db_error(#[case] name: &str) {
        let data = TestValidator {
            name: name.to_string(),
        };

        assert_debug_snapshot!(
            format!("struct-[{name}]"),
            validator::Validate::validate(&data)
                .map_err(|e| into_db_error(&ModelValidationErrors::from(e)))
        );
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
