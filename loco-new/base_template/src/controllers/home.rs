use loco_rs::prelude::*;

use crate::{settings::AppSettings, views::home::HomeResponse};

// No `State` argument to infer the state type from, so name it.
#[debug_handler(state = AppContext)]
pub async fn current(Settings(settings): Settings<AppSettings>) -> Result<Response> {
    format::json(HomeResponse::new("loco", &settings.support_email))
}
