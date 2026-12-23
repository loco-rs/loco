use loco_rs::prelude::*;
use serde::Serialize;

use crate::models::user::User;

pub struct AccountMailer;

impl Mailer for AccountMailer {
    fn defaults() -> MailDefaults {
        MailDefaults::new().from("Acme <hello@acme.example>")
    }
}

/// What the `welcome` templates see.
#[derive(Debug, Serialize)]
pub struct Welcome {
    pub email: String,
    pub sign_in_url: String,
}

impl AccountMailer {
    pub fn welcome(ctx: &AppContext, user: &User) -> Result<Mail<Welcome>> {
        let locals = Welcome {
            email: user.email.clone(),
            sign_in_url: ctx.url_for(crate::controllers::sessions::new, ())?,
        };
        Ok(Self::mail("welcome", locals).to(&user.email).subject("Welcome"))
    }
}
