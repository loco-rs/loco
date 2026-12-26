//! Glue between `validator`, SeaORM hooks and HTTP: hooks can only return `DbErr`.
use std::collections::{BTreeMap, HashMap};

use loco_rs::{
    controller::ErrorDetail,
    model::ModelError,
    validation::{ModelValidationErrors, ValidationError},
    Error,
};
use sea_orm::DbErr;
use serde::Deserialize;

/// A `DbErr` that carries "`field` is not unique" in the shape `Validatable` uses.
#[must_use]
pub fn taken(field: &str) -> DbErr {
    let error = ValidationError {
        code: "unique".into(),
        message: Some("has already been taken".into()),
        params: HashMap::new(),
    };
    ModelValidationErrors {
        errors: BTreeMap::from([(field.to_string(), vec![error])]),
    }
    .into()
}

#[derive(Deserialize)]
struct Message {
    code: String,
    message: Option<String>,
}

/// 422 with `{"errors": {field: [...]}}` when `err` is a validation failure hidden in a `DbErr`,
/// the framework's own error otherwise. Loco answers 400 (or 500 for a hook's `DbErr`) by default.
#[must_use]
pub fn unprocessable(err: ModelError) -> Error {
    if let ModelError::DbErr(DbErr::Custom(json)) = &err {
        if let Ok(errors) = serde_json::from_str::<BTreeMap<String, Vec<Message>>>(json) {
            let errors: BTreeMap<_, Vec<_>> = errors
                .into_iter()
                .map(|(k, v)| {
                    (
                        k,
                        v.into_iter().map(|m| m.message.unwrap_or(m.code)).collect(),
                    )
                })
                .collect();
            return Error::CustomError(
                axum::http::StatusCode::UNPROCESSABLE_ENTITY,
                ErrorDetail {
                    error: None,
                    description: None,
                    errors: serde_json::to_value(errors).ok(),
                },
            );
        }
    }
    err.into()
}
