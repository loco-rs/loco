use async_trait::async_trait;
use chrono::Duration;
use loco_rs::{auth::jwt, hash, prelude::*};
use serde::{Deserialize, Serialize};
use serde_json::Map;
use uuid::Uuid;

pub const MAGIC_LINK_LENGTH: i8 = 32;
pub const MAGIC_LINK_EXPIRATION_MIN: i8 = 5;
pub const RESET_TOKEN_EXPIRATION_MIN: i64 = 30;

#[derive(Debug, Deserialize, Serialize)]
pub struct LoginParams {
    pub email: String,
    pub password: String,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct RegisterParams {
    pub email: String,
    pub password: String,
    pub name: String,
}

// `#[validate(format = f)]` wants `fn(&String) -> bool` for a `String` column (friction B3).
#[allow(clippy::ptr_arg)]
fn is_email(email: &String) -> bool {
    let Some((local, domain)) = email.split_once('@') else {
        return false;
    };
    !local.is_empty()
        && !domain.starts_with('.')
        && !domain.ends_with('.')
        && domain.contains('.')
        && !email.contains(char::is_whitespace)
}

#[model]
pub struct User {
    pub id: Id<User>,
    pub pid: Uuid,
    #[validate(format = is_email, unique)]
    pub email: String,
    pub password: String,
    pub api_key: String,
    #[validate(length(min = 2))]
    pub name: String,
    pub reset_token: Option<String>,
    pub reset_sent_at: Option<Timestamp>,
    pub email_verification_token: Option<String>,
    pub email_verification_sent_at: Option<Timestamp>,
    pub email_verified_at: Option<Timestamp>,
    pub magic_link_token: Option<String>,
    pub magic_link_expiration: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[async_trait]
impl Authenticable for User {
    async fn find_by_api_key(api_key: &str, db: &Db) -> ModelResult<Self> {
        Ok(Self::find_by(Self::api_key.eq(api_key), db)
            .await
            .required()?)
    }

    async fn find_by_claims_key(claims_key: &str, db: &Db) -> ModelResult<Self> {
        Self::find_by_pid(claims_key, db).await
    }
}

impl User {
    /// finds a user by the provided email
    ///
    /// # Errors
    ///
    /// On a DB query error
    pub async fn find_by_email(email: &str, db: &Db) -> orm::Result<Option<Self>> {
        Self::find_by(Self::email.eq(email), db).await
    }

    /// finds a user by the provided verification token
    ///
    /// # Errors
    ///
    /// On a DB query error
    pub async fn find_by_verification_token(token: &str, db: &Db) -> orm::Result<Option<Self>> {
        Self::find_by(Self::email_verification_token.eq(token), db).await
    }

    /// finds a user by the magic token and verify and token expiration
    ///
    /// # Errors
    ///
    /// When could not find user by the given token or DB query error ot token expired
    pub async fn find_by_magic_token(token: &str, db: &Db) -> ModelResult<Self> {
        let user = Self::find_by(Self::magic_link_token.eq(token), db)
            .await
            .required()?;
        if let Some(expired_at) = user.magic_link_expiration {
            if expired_at >= db.now() {
                Ok(user)
            } else {
                tracing::debug!(
                    user_pid = user.pid.to_string(),
                    token_expiration = expired_at.to_string(),
                    "magic token expired for the user."
                );
                Err(ModelError::msg("magic token expired"))
            }
        } else {
            tracing::error!(
                user_pid = user.pid.to_string(),
                "magic link expiration time not exists"
            );
            Err(ModelError::msg("expiration token not exists"))
        }
    }

    /// finds a user by the provided reset token
    ///
    /// # Errors
    ///
    /// When could not find user by the given token or DB query error
    pub async fn find_by_reset_token(token: &str, db: &Db) -> ModelResult<Self> {
        let user = Self::find_by(Self::reset_token.eq(token), db)
            .await
            .required()?;
        if let Some(sent_at) = user.reset_sent_at {
            if sent_at + Duration::minutes(RESET_TOKEN_EXPIRATION_MIN) >= db.now() {
                Ok(user)
            } else {
                tracing::debug!(
                    user_pid = user.pid.to_string(),
                    "reset token expired for the user."
                );
                Err(ModelError::msg("reset token expired"))
            }
        } else {
            tracing::error!(
                user_pid = user.pid.to_string(),
                "reset token sent time does not exist"
            );
            Err(ModelError::msg("reset token sent time not exists"))
        }
    }

    /// finds a user by the provided pid
    ///
    /// # Errors
    ///
    /// When could not find user  or DB query error
    pub async fn find_by_pid(pid: &str, db: &Db) -> ModelResult<Self> {
        let pid = Uuid::parse_str(pid).map_err(|e| ModelError::Any(e.into()))?;
        Ok(Self::find_by(Self::pid.eq(pid), db).await.required()?)
    }

    /// Verifies whether the provided plain password matches the hashed password
    #[must_use]
    pub fn verify_password(&self, password: &str) -> bool {
        hash::verify_password(password, &self.password)
    }

    /// Asynchronously creates a user with a password and saves it to the
    /// database.
    ///
    /// # Errors
    ///
    /// When could not save the user into the DB
    pub async fn create_with_password(params: &RegisterParams, db: &Db) -> ModelResult<Self> {
        let password_hash =
            hash::hash_password(&params.password).map_err(|e| ModelError::Any(e.into()))?;
        // `#[validate(unique)]` on `email` is the existence check; its `Taken` is the starter's
        // `EntityAlreadyExists`. `transaction_as` lets the block fail with `ModelError`.
        db.transaction_as(async |tx| {
            Self::new()
                .pid(Uuid::new_v4())
                .email(params.email.as_str())
                .password(password_hash)
                .api_key(format!("lo-{}", Uuid::new_v4()))
                .name(params.name.as_str())
                .create(tx)
                .await
                .map_err(|err| match err {
                    orm::Error::Validation(ref errors)
                        if errors
                            .kinds_on(Self::email)
                            .any(|kind| matches!(kind, orm::error::ErrorKind::Taken)) =>
                    {
                        ModelError::EntityAlreadyExists
                    }
                    err => ModelError::from(err),
                })
        })
        .await
    }

    /// Sets the email verification information for the user and
    /// updates it in the database.
    ///
    /// # Errors
    ///
    /// when has DB query error
    pub async fn set_email_verification_sent(self, db: &Db) -> orm::Result<Self> {
        self.change()
            .email_verification_sent_at(Some(db.now()))
            .email_verification_token(Some(Uuid::new_v4().to_string()))
            .update(db)
            .await
    }

    /// Sets the information for a reset password request and generates a
    /// unique reset password token.
    ///
    /// # Errors
    ///
    /// when has DB query error
    pub async fn set_forgot_password_sent(self, db: &Db) -> orm::Result<Self> {
        self.change()
            .reset_sent_at(Some(db.now()))
            .reset_token(Some(Uuid::new_v4().to_string()))
            .update(db)
            .await
    }

    /// Records the verification time when a user verifies their email.
    ///
    /// # Errors
    ///
    /// when has DB query error
    pub async fn verified(self, db: &Db) -> orm::Result<Self> {
        self.change()
            .email_verified_at(Some(db.now()))
            // Invalidate the verification token so it cannot be replayed after use.
            .email_verification_token(None)
            .update(db)
            .await
    }

    /// Resets the current user password with a new password.
    ///
    /// # Errors
    ///
    /// when has DB query error or could not hashed the given password
    pub async fn reset_password(self, password: &str, db: &Db) -> ModelResult<Self> {
        let password = hash::hash_password(password).map_err(|e| ModelError::Any(e.into()))?;
        Ok(self
            .change()
            .password(password)
            .reset_token(None)
            .reset_sent_at(None)
            .update(db)
            .await?)
    }

    /// Creates a magic link token for passwordless authentication.
    ///
    /// # Errors
    /// - Returns an error if database update fails
    pub async fn create_magic_link(self, db: &Db) -> orm::Result<Self> {
        let random_str = hash::random_string(MAGIC_LINK_LENGTH as usize);
        let expired = db.now() + Duration::minutes(MAGIC_LINK_EXPIRATION_MIN.into());
        self.change()
            .magic_link_token(Some(random_str))
            .magic_link_expiration(Some(expired))
            .update(db)
            .await
    }

    /// Verifies and invalidates the magic link after successful authentication.
    ///
    /// # Errors
    /// - Returns an error if database update fails
    pub async fn clear_magic_link(self, db: &Db) -> orm::Result<Self> {
        self.change()
            .magic_link_token(None)
            .magic_link_expiration(None)
            .update(db)
            .await
    }

    /// Creates a JWT
    ///
    /// # Errors
    ///
    /// when could not convert user claims to jwt token
    pub fn generate_jwt(&self, secret: &str, expiration: u64) -> ModelResult<String> {
        jwt::JWT::new(secret)
            .generate_token(expiration, self.pid.to_string(), Map::new())
            .map_err(ModelError::from)
    }
}

/// One row of `fixtures/users.yaml`: a user as the fixture stores it, hash and keys included.
#[derive(Debug, Deserialize)]
struct Fixture {
    id: i64,
    pid: Uuid,
    email: String,
    password: String,
    api_key: String,
    name: String,
    created_at: Timestamp,
    updated_at: Timestamp,
}

impl User {
    /// Loads the users of a YAML fixture (`db seed`).
    ///
    /// # Errors
    ///
    /// When the file cannot be read or parsed, or a row cannot be saved.
    pub async fn seed(path: &std::path::Path, db: &Db) -> ModelResult<()> {
        let fixtures: Vec<Fixture> = std::fs::read_to_string(path)
            .map_err(|e| ModelError::Any(e.into()))
            .and_then(|text| serde_yaml::from_str(&text).map_err(|e| ModelError::Any(e.into())))?;
        for f in fixtures {
            Self::new()
                .id(Id::new(f.id))
                .pid(f.pid)
                .email(f.email)
                .password(f.password)
                .api_key(f.api_key)
                .name(f.name)
                .created_at(f.created_at)
                .updated_at(f.updated_at)
                .create(db)
                .await?;
        }
        Ok(())
    }
}
