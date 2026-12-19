//! # Model support for loco-orm models
//!
//! The model error type ([`ModelError`]), the [`Authenticable`] trait the auth extractors
//! call, and (with the `multi-tenancy` feature) explicit tenant scoping.

use async_trait::async_trait;

#[cfg(loco_db)]
mod tenant;
#[cfg(loco_db)]
pub use tenant::{TenantModel, TenantQueryExt};

use crate::validation::ModelValidationErrors;

#[derive(thiserror::Error, Debug)]
#[allow(clippy::module_name_repetitions)]
#[non_exhaustive]
pub enum ModelError {
    #[error("Entity already exists")]
    EntityAlreadyExists,

    #[error("Entity not found")]
    EntityNotFound,

    #[error(transparent)]
    Validation(#[from] ModelValidationErrors),

    #[cfg(feature = "auth")]
    #[error("jwt error")]
    Jwt(#[from] crate::auth::jwt::JWTError),

    /// Any other ORM error. `NotFound`, `UniqueViolation` and `Validation` never land
    /// here: [`From<loco_orm::Error>`] files them under the variants above.
    /// Boxed to keep `ModelError` (and `Result<_, ModelError>`) small.
    #[error(transparent)]
    Orm(Box<loco_orm::Error>),

    #[error(transparent)]
    Any(#[from] Box<dyn std::error::Error + Send + Sync>),

    #[error("{0}")]
    Message(String),
}

impl From<loco_orm::Error> for ModelError {
    fn from(err: loco_orm::Error) -> Self {
        match err {
            loco_orm::Error::NotFound { .. } => Self::EntityNotFound,
            loco_orm::Error::UniqueViolation(_) => Self::EntityAlreadyExists,
            loco_orm::Error::Validation(errors) => Self::Validation(errors.into()),
            other => Self::Orm(Box::new(other)),
        }
    }
}

/// A `db.transaction_with(..)` block can return `ModelResult`: the ORM error inside is what
/// `TxOptions::retry` looks at.
impl loco_orm::AsDbError for ModelError {
    fn as_db_error(&self) -> Option<&loco_orm::Error> {
        match self {
            Self::Orm(err) => Some(err),
            _ => None,
        }
    }
}

#[allow(clippy::module_name_repetitions)]
pub type ModelResult<T, E = ModelError> = std::result::Result<T, E>;

impl ModelError {
    #[must_use]
    pub fn wrap(err: impl std::error::Error + Send + Sync + 'static) -> Self {
        Self::Any(Box::new(err))
    }

    #[must_use]
    pub fn to_msg(err: impl std::error::Error + Send + Sync + 'static) -> Self {
        Self::Message(err.to_string())
    }

    #[must_use]
    pub fn msg(s: &str) -> Self {
        Self::Message(s.to_string())
    }
}

#[async_trait]
#[diagnostic::on_unimplemented(
    message = "`{Self}` does not implement `Authenticable`",
    label = "the user model used for authentication must implement `Authenticable`",
    note = "implement `find_by_api_key` and `find_by_claims_key` on your user model (see `src/models/users.rs` in the saas starter)"
)]
pub trait Authenticable: Clone {
    async fn find_by_api_key(api_key: &str, db: &loco_orm::Db) -> ModelResult<Self>;
    async fn find_by_claims_key(claims_key: &str, db: &loco_orm::Db) -> ModelResult<Self>;
}
