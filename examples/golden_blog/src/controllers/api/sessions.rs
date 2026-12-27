use loco_rs::prelude::*;
use serde::Deserialize;

use crate::models::user::User;

#[derive(FilteredDebug, Deserialize)]
pub struct SessionParams {
    pub email: String,
    pub password: String,
}

pub async fn create(session: Session, Json(params): Json<SessionParams>) -> Result<Response> {
    let by_email = User::email.eq(params.email.as_str());
    let Some(user) = User::authenticate_by(by_email, &params.password).await? else {
        return unauthorized("Try another email address or password.");
    };
    format::render()
        .session(session.renew().set_user_id(user.id.to_string()))?
        .status(StatusCode::NO_CONTENT)
        .empty()
}

pub async fn destroy(session: Session) -> Result<Response> {
    format::render()
        .session(session.clear())?
        .status(StatusCode::NO_CONTENT)
        .empty()
}
