//! The `errors:` block: how the framework answers a request that failed.

use serde::{Deserialize, Serialize};

/// How errors are turned into responses.
///
/// ```yaml
/// # config/<env>.yaml, top level, next to `server:`
/// errors:
///   validation_response: unprocessable_entity
/// ```
///
/// The whole block is optional. Read it from
/// [`Config::errors`](super::Config).
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize, Serialize)]
#[non_exhaustive]
pub struct Errors {
    /// The status and body of a failed validation; see
    /// [`ValidationResponse`].
    #[serde(default)]
    pub validation_response: ValidationResponse,
}

/// The response to a failed validation: an
/// [`Error::Validation`](crate::Error::Validation), a model validation error,
/// or a rejected [`Valid`](crate::controller::extractor::valid::Valid)
/// extractor.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum ValidationResponse {
    /// `400` with `{"errors": {field: [{code, message, params}]}}`. The
    /// default in 1.x, and what apps created before this setting get.
    #[default]
    Legacy,
    /// `422` with
    /// `{"error": "unprocessable_entity", "description": "Validation failed",
    /// "errors": {field: ["message", ...]}}`. What `loco new` writes, and the
    /// default in 2.0.
    UnprocessableEntity,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_block_and_missing_key_are_legacy() {
        let errors: Errors = serde_yaml::from_str("{}").unwrap();
        assert_eq!(errors.validation_response, ValidationResponse::Legacy);
        assert_eq!(
            Errors::default().validation_response,
            ValidationResponse::Legacy
        );
    }

    #[test]
    fn reads_unprocessable_entity() {
        let errors: Errors =
            serde_yaml::from_str("validation_response: unprocessable_entity").unwrap();
        assert_eq!(
            errors.validation_response,
            ValidationResponse::UnprocessableEntity
        );
        let errors: Errors = serde_yaml::from_str("validation_response: legacy").unwrap();
        assert_eq!(errors.validation_response, ValidationResponse::Legacy);
    }
}
