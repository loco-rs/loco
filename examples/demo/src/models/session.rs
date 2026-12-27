use loco_rs::{auth::jwt::JWT, prelude::*};
use serde_json::Map;

use super::user::User;

/// One client a user is signed in on. The JWT names this row, so deleting it ends the token.
#[model(crate = loco_rs::orm, timestamps)]
#[belongs_to(user: User)]
pub struct Session {
    pub id: Id<Session>,
    #[column(secure_token(length = 36))]
    pub token: String,
    pub ip_address: Option<String>,
    pub user_agent: Option<String>,
}

impl Session {
    /// Signs `user` in from the client at `ip`.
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
    pub async fn end(token: &str) -> orm::Result<u64> {
        Self::filter(Self::token.eq(token)).delete_all().await
    }

    /// The JWT a client sends as `Authorization: Bearer <token>`.
    pub fn jwt(&self, ctx: &AppContext) -> Result<String> {
        let jwt = ctx.config.get_jwt_config()?;
        JWT::new(&jwt.secret)
            .generate_token(jwt.expiration, self.token.clone(), Map::new())
            .map_err(Error::msg)
    }
}
