use loco_rs::prelude::*;

use crate::{
    dtos::users::{CurrentResponse, LoginResponse},
    models::users::{LoginParams, RegisterParams, User},
};

#[debug_handler]
async fn register(
    State(ctx): State<AppContext>,
    Json(params): Json<RegisterParams>,
) -> Result<Response> {
    let user = User::create_with_password(&params, &ctx.db).await?;
    let jwt = ctx.config.get_jwt_config()?;
    let token = user.generate_jwt(&jwt.secret, jwt.expiration)?;
    Ok((StatusCode::CREATED, Json(LoginResponse::new(&user, &token))).into_response())
}

#[debug_handler]
async fn login(State(ctx): State<AppContext>, Json(params): Json<LoginParams>) -> Result<Response> {
    let Some(user) = User::find_by_email(&params.email, &ctx.db).await? else {
        return unauthorized("Invalid credentials!");
    };
    if !user.verify_password(&params.password) {
        return unauthorized("Invalid credentials!");
    }
    let jwt = ctx.config.get_jwt_config()?;
    let token = user.generate_jwt(&jwt.secret, jwt.expiration)?;
    format::json(LoginResponse::new(&user, &token))
}

async fn current(auth::JWTWithUser { user, .. }: auth::JWTWithUser<User>) -> Result<Response> {
    format::json(CurrentResponse::from(&user))
}

pub fn routes() -> Routes {
    Routes::new()
        .prefix("/api/auth")
        .add("/register", post(register))
        .add("/login", post(login))
        .add("/current", get(current))
}
