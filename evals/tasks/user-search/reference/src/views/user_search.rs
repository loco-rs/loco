// `Pager`/`PagerMeta` come from the prelude. This file used to reach for
// `loco_rs::controller::views::pagination::{..}` by hand, which is what an
// agent cannot guess — and the eval caught one hand-rolling the envelope
// instead. The deep import staying gone is the regression test.
use loco_rs::prelude::*;
use serde::{Deserialize, Serialize};

use crate::models::user::User;

/// The public projection of a user.
///
/// The `User` model carries `password_digest`, so it never goes on the wire
/// itself. Only these three fields are public.
#[derive(Debug, Deserialize, Serialize)]
pub struct UserSummary {
    pub id: i64,
    pub name: Option<String>,
    pub email: String,
}

impl From<&User> for UserSummary {
    fn from(user: &User) -> Self {
        Self {
            id: user.id.into_inner(),
            name: user.name.clone(),
            email: user.email.clone(),
        }
    }
}

impl UserSummary {
    /// Wraps a page of users in the framework's pager envelope.
    #[must_use]
    pub fn page(page: orm::Page<User>) -> Pager<Vec<Self>> {
        Pager::from(page.map(|user| Self::from(&user)))
    }
}
