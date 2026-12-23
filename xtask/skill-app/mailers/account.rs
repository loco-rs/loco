use loco_rs::prelude::*;

use crate::models::user::User;

pub struct AccountMailer;

impl AccountMailer {
    pub async fn send_welcome(_ctx: &AppContext, _user: &User) -> Result<()> {
        Ok(())
    }
}
