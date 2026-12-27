use axum::http::HeaderMap;
use loco_rs::{auth::session::SessionId, prelude::*};

use crate::{
    models::{
        session::Session,
        user::{LoginParams, RegisterParams, User},
    },
    views::users::{CurrentView, LoginView},
};

pub async fn register(
    State(ctx): State<AppContext>,
    ip: RemoteIP,
    headers: HeaderMap,
    Json(params): Json<RegisterParams>,
) -> Result<Response> {
    let user = User::create_with_password(&params).await?;
    let token = Session::start(&user, ip, user_agent(&headers))
        .await?
        .jwt(&ctx)?;
    format::render()
        .status(StatusCode::CREATED)
        .json(LoginView::new(&user, &token))
}

pub async fn login(
    State(ctx): State<AppContext>,
    ip: RemoteIP,
    headers: HeaderMap,
    Json(params): Json<LoginParams>,
) -> Result<Response> {
    let Some(user) = User::find_by_email(&params.email).await? else {
        return unauthorized("Invalid credentials!");
    };
    if !user.verify_password(&params.password) {
        return unauthorized("Invalid credentials!");
    }
    let token = Session::start(&user, ip, user_agent(&headers))
        .await?
        .jwt(&ctx)?;
    format::json(LoginView::new(&user, &token))
}

/// Ends the session the token names: the token stops working.
pub async fn logout(SessionId(token): SessionId) -> Result<Response> {
    Session::end(&token).await?;
    format::empty_json()
}

pub async fn current(CurrentUser(user): CurrentUser<User>) -> Result<Response> {
    format::json(CurrentView::new(&user))
}

fn user_agent(headers: &HeaderMap) -> Option<&str> {
    headers
        .get(header::USER_AGENT)
        .and_then(|v| v.to_str().ok())
}
