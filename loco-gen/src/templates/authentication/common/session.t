to: "src/models/session.rs"
skip_exists: true
message: "Model `Session` added in `src/models/session.rs`."
injections:
- into: "src/models/mod.rs"
  append: true
  skip_if: "pub mod session;"
  content: "pub mod session;"
{% if lists_models -%}
- into: "src/app.rs"
  before: "// models-inject"
  skip_if: "models::session::Session>"
  content: "        models.register::<crate::models::session::Session>();"
{% endif -%}
---
use loco_rs::prelude::*;

use super::user::User;

/// One browser or device a user is signed in on. List them with
/// `Session::filter(Session::user_id.eq(user.id))`; `destroy` signs one out.
#[model(crate = loco_rs::orm, timestamps)]
#[belongs_to(user: User)]
pub struct Session {
    pub id: Id<Session>,
    /// What the client holds, signed. Random, so a deleted row's is never
    /// anyone else's.
    #[column(secure_token(length = 36))]
    pub token: String,
    pub ip_address: Option<String>,
    pub user_agent: Option<String>,
}

impl Session {
    /// Signs `user` in from the client at `ip`.
    ///
    /// # Errors
    ///
    /// When the insert fails.
    pub async fn start(user: &User, ip: RemoteIP, user_agent: Option<&str>) -> orm::Result<Self> {
        let ip = match ip {
            RemoteIP::Forwarded(ip) | RemoteIP::Socket(ip) => Some(ip.to_string()),
            RemoteIP::None => None,
        };
        Self::new()
            .set(Self::user_id, user.id)
            .set(Self::ip_address, ip)
            .set(Self::user_agent, user_agent.map(str::to_owned))
            .create()
            .await
    }

    /// Ends the session that holds `token`, if there is one.
    ///
    /// # Errors
    ///
    /// When the delete fails.
    pub async fn end(token: &str) -> orm::Result<u64> {
        Self::filter(Self::token.eq(token)).delete_all().await
    }

    /// Deletes the sessions started more than `days` days ago and returns how
    /// many. Nothing does this by itself: call it from a scheduled task. A
    /// browser that still holds one has to sign in again.
    ///
    /// # Errors
    ///
    /// When the delete fails.
    pub async fn purge_older_than(days: u16) -> orm::Result<u64> {
        let oldest = loco_rs::clock::now() - chrono::Duration::days(days.into());
        Self::filter(Self::created_at.lt(oldest)).delete_all().await
    }
}
