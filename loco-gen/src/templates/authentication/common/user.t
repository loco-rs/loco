to: "src/models/user.rs"
skip_exists: true
message: "Model `User` added in `src/models/user.rs`."
injections:
- into: "src/models/mod.rs"
  append: true
  skip_if: "pub mod user;"
  content: "pub mod user;"
{% if lists_models -%}
- into: "src/app.rs"
  at: models
  skip_if: "register::<(crate::models::user::)?User>"
  content: "        models.register::<crate::models::user::User>();"
{% endif -%}
- into: "src/app.rs"
  at: hooks
  skip_if: "fn authentication\\("
  content: |2
        fn authentication() -> loco_rs::auth::Authentication {
            loco_rs::auth::Authentication::by::<crate::models::user::User>()
        }

---
use loco_rs::prelude::*;

use super::session::Session;

/// Someone who can sign in.
///
/// `#[has_secure_password]` adds the `password_digest` column and the
/// `password` that is set but never stored; `authenticate` checks one against
/// the digest. A bcrypt digest from another app still signs in, and is
/// replaced by an argon2id one then.
///
/// A new password set with `change()` leaves the user signed in everywhere, as
/// in Rails. `reset_password` ends the sessions; after a `change()` of your
/// own, call `sign_out_everywhere`.
#[model(crate = loco_rs::orm, timestamps)]
#[derive(serde::Deserialize)]
#[has_secure_password(algorithm = argon2id)]
#[has_many(sessions: Session, dependent = delete)]
pub struct User {
    pub id: Id<User>,
    #[column(normalize = normalize_email)]
    #[validate(email, uniqueness)]
    pub email: String,
}

#[allow(
    clippy::needless_pass_by_value,
    reason = "`normalize` takes `fn(String) -> String`"
)]
fn normalize_email(email: String) -> String {
    email.trim().to_lowercase()
}

impl User {
    /// Creates a user who can sign in with `password`.
    ///
    /// # Errors
    ///
    /// When the email or the password is not valid, or the email is taken.
    pub async fn register(email: &str, password: &str) -> orm::Result<Self> {
        Self::new()
            .set(Self::email, email)
            .set(Self::password, password)
            .create()
            .await
    }

    /// The user with this email address.
    ///
    /// # Errors
    ///
    /// When the query fails.
    pub async fn find_by_email(email: &str) -> orm::Result<Option<Self>> {
        Self::find_by(Self::email.eq(email)).await
    }

    /// Sets a new password and signs the user out everywhere. `None` when the
    /// password has changed since this user was loaded: of two requests with one
    /// reset link, only the first sets a password.
    ///
    /// # Errors
    ///
    /// When the password is not valid or the confirmation differs from it.
    pub async fn reset_password(self, password: &str, confirmation: &str) -> orm::Result<Option<Self>> {
        // An empty string would leave the password as it is; none is an error.
        let password = Some(password.to_owned()).filter(|p| !p.is_empty());
        // Hashed first: the transaction would hold its connection meanwhile.
        let change = self
            .change()
            .set(Self::password, password)
            .set(Self::password_confirmation, confirmation)
            .hash_passwords()
            .await?;
        orm::transaction(async |_| {
            // Locked, so that a second request waits here and then finds nothing.
            let unchanged = Self::filter(Self::id.eq(self.id))
                .filter(Self::password_digest.eq(self.password_digest.as_str()));
            if unchanged.lock().first().await?.is_none() {
                return Ok(None);
            }
            let user = change.update().await?;
            user.sign_out_everywhere().await?;
            Ok(Some(user))
        })
        .await
    }

    /// Ends every session of this user.
    ///
    /// # Errors
    ///
    /// When the delete fails.
    pub async fn sign_out_everywhere(&self) -> orm::Result<u64> {
        Session::filter(Session::user_id.eq(self.id)).delete_all().await
    }
}

/// What `CurrentUser<User>` loads: the user of the session whose token the
/// request holds. Deleting the session signs that browser out.
#[async_trait]
impl SessionUser for User {
    async fn find_by_session_id(_ctx: &AppContext, token: &str) -> Result<Option<Self>> {
        let owner = Self::query().joins(Self::sessions).filter(Session::token.eq(token));
        Ok(owner.first().await?)
    }
}
