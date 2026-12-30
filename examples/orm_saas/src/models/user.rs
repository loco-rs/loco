use chrono::Duration;
use loco_rs::{hash, prelude::*};
use serde::{Deserialize, Serialize};

use super::session::Session;

pub const MAGIC_LINK_LENGTH: i8 = 32;
pub const MAGIC_LINK_EXPIRATION_MIN: i8 = 5;
pub const RESET_TOKEN_EXPIRATION_MIN: i64 = 30;

#[derive(FilteredDebug, Deserialize, Serialize)]
pub struct LoginParams {
    pub email: String,
    pub password: String,
}

#[derive(FilteredDebug, Deserialize, Serialize)]
pub struct RegisterParams {
    pub email: String,
    pub password: String,
    pub name: String,
}

/// A new user's API key: `lo-` and a random UUID.
fn new_api_key() -> String {
    format!("lo-{}", Uuid::new_v4())
}

#[model(crate = loco_rs::orm, timestamps)]
#[derive(Deserialize)]
#[has_many(sessions: Session, dependent = delete)]
pub struct User {
    pub id: Id<User>,
    #[column(generate = Uuid::new_v4)]
    pub pid: Uuid,
    #[validate(email, uniqueness)]
    pub email: String,
    pub password: String,
    #[column(generate = new_api_key)]
    pub api_key: String,
    #[validate(length(minimum = 2))]
    pub name: String,
    pub reset_token: Option<String>,
    pub reset_sent_at: Option<Timestamp>,
    pub email_verification_token: Option<String>,
    pub email_verification_sent_at: Option<Timestamp>,
    pub email_verified_at: Option<Timestamp>,
    pub magic_link_token: Option<String>,
    pub magic_link_expiration: Option<Timestamp>,
}

/// What `CurrentUser<User>` loads: the owner of the session the token names.
#[async_trait]
impl SessionUser for User {
    async fn find_by_session_id(_ctx: &AppContext, token: &str) -> Result<Option<Self>> {
        let owner = Self::query()
            .joins(Self::sessions)
            .filter(Session::token.eq(token));
        Ok(owner.first().await?)
    }

    /// Used once `api_key` is in `auth.strategies`.
    async fn find_by_api_key(_ctx: &AppContext, key: &str) -> Result<Option<Self>> {
        Ok(Self::find_by(Self::api_key.eq(key)).await?)
    }
}

impl User {
    /// finds a user by the provided email
    ///
    /// # Errors
    ///
    /// On a DB query error
    pub async fn find_by_email(email: &str) -> orm::Result<Option<Self>> {
        Self::find_by(Self::email.eq(email)).await
    }

    /// finds a user by the provided verification token
    ///
    /// # Errors
    ///
    /// On a DB query error
    pub async fn find_by_verification_token(token: &str) -> orm::Result<Option<Self>> {
        Self::find_by(Self::email_verification_token.eq(token)).await
    }

    /// finds a user by the magic token and verify and token expiration
    ///
    /// # Errors
    ///
    /// When could not find user by the given token or DB query error ot token expired
    pub async fn find_by_magic_token(token: &str) -> ModelResult<Self> {
        let user = Self::find_by(Self::magic_link_token.eq(token))
            .await
            .required()?;
        if let Some(expired_at) = user.magic_link_expiration {
            if expired_at >= loco_rs::clock::now() {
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
    pub async fn find_by_reset_token(token: &str) -> ModelResult<Self> {
        let user = Self::find_by(Self::reset_token.eq(token))
            .await
            .required()?;
        if let Some(sent_at) = user.reset_sent_at {
            if sent_at + Duration::minutes(RESET_TOKEN_EXPIRATION_MIN) >= loco_rs::clock::now() {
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
    pub async fn find_by_pid(pid: &str) -> ModelResult<Self> {
        let pid = Uuid::parse_str(pid).map_err(|e| ModelError::Any(e.into()))?;
        Ok(Self::find_by(Self::pid.eq(pid)).await.required()?)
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
    pub async fn create_with_password(params: &RegisterParams) -> ModelResult<Self> {
        let password_hash =
            hash::hash_password(&params.password).map_err(|e| ModelError::Any(e.into()))?;
        // `#[validate(uniqueness)]` on `email` is the existence check; its `Taken` is the
        // starter's `EntityAlreadyExists`.
        Self::new()
            .set(User::email, params.email.as_str())
            .set(User::password, password_hash)
            .set(User::name, params.name.as_str())
            .create()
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
    }

    /// Sets the email verification information for the user and
    /// updates it in the database.
    ///
    /// # Errors
    ///
    /// when has DB query error
    pub async fn set_email_verification_sent(self) -> orm::Result<Self> {
        self.change()
            .set(
                User::email_verification_sent_at,
                Some(loco_rs::clock::now()),
            )
            .set(
                User::email_verification_token,
                Some(Uuid::new_v4().to_string()),
            )
            .update()
            .await
    }

    /// Sets the information for a reset password request and generates a
    /// unique reset password token.
    ///
    /// # Errors
    ///
    /// when has DB query error
    pub async fn set_forgot_password_sent(self) -> orm::Result<Self> {
        self.change()
            .set(User::reset_sent_at, Some(loco_rs::clock::now()))
            .set(User::reset_token, Some(Uuid::new_v4().to_string()))
            .update()
            .await
    }

    /// Records the verification time when a user verifies their email.
    ///
    /// # Errors
    ///
    /// when has DB query error
    pub async fn verified(self) -> orm::Result<Self> {
        self.change()
            .set(User::email_verified_at, Some(loco_rs::clock::now()))
            // Invalidate the verification token so it cannot be replayed after use.
            .set(User::email_verification_token, None)
            .update()
            .await
    }

    /// Resets the current user password with a new password and signs the user out everywhere.
    /// `None` when the password has changed since this user was loaded, so one token sets one
    /// password.
    ///
    /// # Errors
    ///
    /// when has DB query error or could not hashed the given password
    pub async fn reset_password(self, password: &str) -> ModelResult<Option<Self>> {
        let password = hash::hash_password(password).map_err(|e| ModelError::Any(e.into()))?;
        let user = orm::transaction(async |_| {
            let unchanged = Self::filter(Self::id.eq(self.id))
                .filter(Self::password.eq(self.password.as_str()));
            if unchanged.lock().first().await?.is_none() {
                return Ok(None);
            }
            let user = self
                .change()
                .set(User::password, password)
                .set(User::reset_token, None)
                .set(User::reset_sent_at, None)
                .update()
                .await?;
            user.sign_out_everywhere().await?;
            Ok::<_, orm::Error>(Some(user))
        })
        .await?;
        Ok(user)
    }

    /// Ends every session of the user: no token issued to them works any more.
    ///
    /// # Errors
    ///
    /// when has DB query error
    pub async fn sign_out_everywhere(&self) -> orm::Result<u64> {
        self.related(Self::sessions).delete_all().await
    }

    /// Creates a magic link token for passwordless authentication.
    ///
    /// # Errors
    /// - Returns an error if database update fails
    pub async fn create_magic_link(self) -> orm::Result<Self> {
        let random_str = hash::random_string(MAGIC_LINK_LENGTH as usize);
        let expired = loco_rs::clock::now() + Duration::minutes(MAGIC_LINK_EXPIRATION_MIN.into());
        self.change()
            .set(User::magic_link_token, Some(random_str))
            .set(User::magic_link_expiration, Some(expired))
            .update()
            .await
    }

    /// Invalidates the magic link after successful authentication. `None` when it was
    /// already used, so one link signs in once.
    ///
    /// # Errors
    /// - Returns an error if database update fails
    pub async fn clear_magic_link(self) -> orm::Result<Option<Self>> {
        let Some(token) = self.magic_link_token.as_deref() else {
            return Ok(None);
        };
        orm::transaction(async |_| {
            let unused =
                Self::filter(Self::id.eq(self.id)).filter(Self::magic_link_token.eq(token));
            if unused.lock().first().await?.is_none() {
                return Ok(None);
            }
            self.change()
                .set(User::magic_link_token, None)
                .set(User::magic_link_expiration, None)
                .update()
                .await
                .map(Some)
        })
        .await
    }
}
