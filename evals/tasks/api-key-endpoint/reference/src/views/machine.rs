use serde::{Deserialize, Serialize};

use crate::models::user::User;

/// What a machine client is allowed to see about itself.
///
/// The model also carries `password_digest` and `api_key`; neither belongs on
/// the wire.
#[derive(Debug, Deserialize, Serialize)]
pub struct MachineIdentity {
    pub id: i64,
    pub name: Option<String>,
}

impl MachineIdentity {
    #[must_use]
    pub fn new(user: &User) -> Self {
        Self {
            id: user.id.into_inner(),
            name: user.name.clone(),
        }
    }
}
