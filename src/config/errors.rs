//! The `errors:` block: how the framework answers a request that failed.

use serde::{Deserialize, Serialize};

/// How errors are turned into responses.
///
/// ```yaml
/// # config/<env>.yaml, top level, next to `server:`
/// errors:
///   validation_response: unprocessable_entity
///   pages: true
/// ```
///
/// The whole block is optional. Read it from
/// [`Config::errors`](super::Config).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[non_exhaustive]
pub struct Errors {
    /// The status and body of a failed validation; see
    /// [`ValidationResponse`].
    #[serde(default)]
    pub validation_response: ValidationResponse,

    /// Answer a browser's failed request with the HTML page
    /// `assets/views/errors/<status>.html` when the app has that template
    /// (Rails' `public/404.html`). JSON clients always get JSON, and an app
    /// without the template is unchanged, so this defaults to `true`; set it
    /// to `false` to always answer with JSON. See
    /// [`error_pages`](crate::controller::middleware::error_pages).
    #[serde(default = "default_pages")]
    pub pages: bool,

    /// Answer a server error in development with the line that raised it, the
    /// request and the queries it ran, as Rails' debug page; JSON clients get
    /// them in a `debug` member. Unset means on in development. Never used in
    /// other environments.
    #[serde(default)]
    pub debug_page: Option<bool>,

    /// Where `ctx.errors.report(..)` goes: the names of
    /// [`ErrorSink`](crate::error_reporter::ErrorSink)s. `log` is built in.
    #[serde(default = "default_sinks")]
    pub sinks: Vec<String>,
}

fn default_sinks() -> Vec<String> {
    vec!["log".to_string()]
}

const fn default_pages() -> bool {
    true
}

impl Default for Errors {
    fn default() -> Self {
        Self {
            validation_response: ValidationResponse::default(),
            pages: default_pages(),
            debug_page: None,
            sinks: default_sinks(),
        }
    }
}

/// The response to a failed validation: an
/// [`Error::Validation`](crate::Error::Validation), a model validation error,
/// or a rejected [`Valid`](crate::controller::extractor::valid::Valid)
/// extractor.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum ValidationResponse {
    /// `400` with `{"errors": {field: [{code, message, params}]}}`: the 1.x
    /// shape, opt-in with `validation_response: bad_request` (`legacy` is
    /// accepted too).
    #[serde(rename = "bad_request", alias = "legacy")]
    Legacy,
    /// `422` with
    /// `{"error": "unprocessable_entity", "description": "Validation failed",
    /// "errors": {field: ["message", ...]}}`, as Rails answers a failed
    /// validation. The default.
    #[default]
    UnprocessableEntity,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_block_and_missing_key_are_unprocessable_entity() {
        let errors: Errors = serde_yaml::from_str("{}").unwrap();
        assert_eq!(
            errors.validation_response,
            ValidationResponse::UnprocessableEntity
        );
        assert_eq!(
            Errors::default().validation_response,
            ValidationResponse::UnprocessableEntity
        );
    }

    #[test]
    fn pages_default_on_and_can_be_turned_off() {
        let errors: Errors = serde_yaml::from_str("{}").unwrap();
        assert!(errors.pages);
        assert!(Errors::default().pages);
        let errors: Errors = serde_yaml::from_str("pages: false").unwrap();
        assert!(!errors.pages);
    }

    #[test]
    fn reads_unprocessable_entity() {
        let errors: Errors =
            serde_yaml::from_str("validation_response: unprocessable_entity").unwrap();
        assert_eq!(
            errors.validation_response,
            ValidationResponse::UnprocessableEntity
        );
        let errors: Errors = serde_yaml::from_str("validation_response: bad_request").unwrap();
        assert_eq!(errors.validation_response, ValidationResponse::Legacy);
        let errors: Errors = serde_yaml::from_str("validation_response: legacy").unwrap();
        assert_eq!(errors.validation_response, ValidationResponse::Legacy);
    }
}
