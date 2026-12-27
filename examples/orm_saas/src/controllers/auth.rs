use crate::{
    mailers::auth::AuthMailer,
    models::{
        session::Session,
        user::{LoginParams, RegisterParams, User},
    },
    views::auth::{CurrentResponse, LoginResponse},
};
use axum::http::HeaderMap;
use loco_rs::{auth::session::SessionId, prelude::*};
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::sync::OnceLock;

pub static EMAIL_DOMAIN_RE: OnceLock<Regex> = OnceLock::new();

fn get_allow_email_domain_re() -> &'static Regex {
    EMAIL_DOMAIN_RE.get_or_init(|| {
        Regex::new(r"@example\.com$|@gmail\.com$").expect("Failed to compile regex")
    })
}

#[derive(FilteredDebug, Deserialize, Serialize)]
pub struct ForgotParams {
    pub email: String,
}

#[derive(FilteredDebug, Deserialize, Serialize)]
pub struct ResetParams {
    pub token: String,
    pub password: String,
}

#[derive(FilteredDebug, Deserialize, Serialize)]
pub struct MagicLinkParams {
    pub email: String,
}

#[derive(FilteredDebug, Deserialize, Serialize)]
pub struct ResendVerificationParams {
    pub email: String,
}

/// Register function creates a new user with the given parameters and sends a
/// welcome email to the user
pub async fn register(
    State(ctx): State<AppContext>,
    Json(params): Json<RegisterParams>,
) -> Result<Response> {
    let res = User::create_with_password(&params).await;

    let user = match res {
        Ok(user) => user,
        Err(err) => {
            tracing::info!(
                message = err.to_string(),
                user_email = &params.email,
                "could not register user",
            );
            return format::json(());
        }
    };

    let user = user.set_email_verification_sent().await?;

    AuthMailer::send_welcome(&ctx, &user).await?;

    format::json(())
}

/// Verify register user. if the user not verified his email, he can't login to
/// the system.
///
/// # Errors
///
/// When the token is unknown or the user cannot be saved.
pub async fn verify(Path(token): Path<String>) -> Result<Response> {
    let Some(user) = User::find_by_verification_token(&token).await? else {
        return unauthorized("invalid token");
    };

    if user.email_verified_at.is_some() {
        tracing::info!(pid = user.pid.to_string(), "user already verified");
    } else {
        let user = user.verified().await?;
        tracing::info!(pid = user.pid.to_string(), "user verified");
    }

    format::json(())
}

/// In case the user forgot his password  this endpoints generate a forgot token
/// and send email to the user. In case the email not found in our DB, we are
/// returning a valid request for security reasons (not exposing users DB
/// list).
pub async fn forgot(
    State(ctx): State<AppContext>,
    Json(params): Json<ForgotParams>,
) -> Result<Response> {
    let Some(user) = User::find_by_email(&params.email).await? else {
        // we don't want to expose our users email. if the email is invalid we still
        // returning success to the caller
        return format::json(());
    };

    let user = user.set_forgot_password_sent().await?;

    AuthMailer::forgot_password(&ctx, &user).await?;

    format::json(())
}

/// reset user password by the given parameters
pub async fn reset(Json(params): Json<ResetParams>) -> Result<Response> {
    let Ok(user) = User::find_by_reset_token(&params.token).await else {
        // we don't want to expose our users email. if the email is invalid we still
        // returning success to the caller
        tracing::info!("reset token not found");

        return format::json(());
    };
    if user.reset_password(&params.password).await?.is_none() {
        tracing::info!("reset token already used");
    }

    format::json(())
}

/// Signs the user in: starts a session and returns the token that names it
pub async fn login(
    State(ctx): State<AppContext>,
    ip: RemoteIP,
    headers: HeaderMap,
    Json(params): Json<LoginParams>,
) -> Result<Response> {
    let Some(user) = User::find_by_email(&params.email).await? else {
        tracing::debug!(
            email = params.email,
            "login attempt with non-existent email"
        );
        return unauthorized("Invalid credentials!");
    };

    let valid = user.verify_password(&params.password);

    if !valid {
        return unauthorized("unauthorized!");
    }

    let token = Session::start(&user, ip, user_agent(&headers))
        .await?
        .jwt(&ctx)?;

    format::json(LoginResponse::new(&user, &token))
}

/// Ends the session the token names: the token stops working.
pub async fn logout(SessionId(token): SessionId) -> Result<Response> {
    Session::end(&token).await?;
    format::empty_json()
}

pub async fn current(CurrentUser(user): CurrentUser<User>) -> Result<Response> {
    format::json(CurrentResponse::new(&user))
}

/// Magic link authentication provides a secure and passwordless way to log in to the application.
///
/// # Flow
/// 1. **Request a Magic Link**:
///    A registered user sends a POST request to `/magic-link` with their email.
///    If the email exists, a short-lived, one-time-use token is generated and sent to the user's email.
///    For security and to avoid exposing whether an email exists, the response always returns 200, even if the email is invalid.
///
/// 2. **Click the Magic Link**:
///    The user clicks the link (/magic-link/{token}), which validates the token and its expiration.
///    If valid, the server generates a JWT and responds with a [`LoginResponse`].
///    If invalid or expired, an unauthorized response is returned.
///
/// This flow enhances security by avoiding traditional passwords and providing a seamless login experience.
pub async fn magic_link(
    State(ctx): State<AppContext>,
    Json(params): Json<MagicLinkParams>,
) -> Result<Response> {
    let email_regex = get_allow_email_domain_re();
    if !email_regex.is_match(&params.email) {
        tracing::debug!(
            email = params.email,
            "The provided email is invalid or does not match the allowed domains"
        );
        return bad_request("invalid request");
    }

    let Some(user) = User::find_by_email(&params.email).await? else {
        // we don't want to expose our users email. if the email is invalid we still
        // returning success to the caller
        tracing::debug!(email = params.email, "user not found by email");
        return format::empty_json();
    };

    let user = user.create_magic_link().await?;
    AuthMailer::send_magic_link(&ctx, &user).await?;

    format::empty_json()
}

/// Verifies a magic link token and authenticates the user.
///
/// # Errors
///
/// When the token is unknown or expired, or a JWT cannot be issued.
pub async fn magic_link_verify(
    Path(token): Path<String>,
    State(ctx): State<AppContext>,
    ip: RemoteIP,
    headers: HeaderMap,
) -> Result<Response> {
    let Ok(user) = User::find_by_magic_token(&token).await else {
        // we don't want to expose our users email. if the email is invalid we still
        // returning success to the caller
        return unauthorized("unauthorized!");
    };

    let Some(user) = user.clear_magic_link().await? else {
        return unauthorized("unauthorized!");
    };

    let token = Session::start(&user, ip, user_agent(&headers))
        .await?
        .jwt(&ctx)?;

    format::json(LoginResponse::new(&user, &token))
}

pub async fn resend_verification_email(
    State(ctx): State<AppContext>,
    Json(params): Json<ResendVerificationParams>,
) -> Result<Response> {
    let Some(user) = User::find_by_email(&params.email).await? else {
        tracing::info!(
            email = params.email,
            "User not found for resend verification"
        );
        return format::json(());
    };

    if user.email_verified_at.is_some() {
        tracing::info!(
            pid = user.pid.to_string(),
            "User already verified, skipping resend"
        );
        return format::json(());
    }

    let user = user.set_email_verification_sent().await?;

    AuthMailer::send_welcome(&ctx, &user).await?;
    tracing::info!(pid = user.pid.to_string(), "Verification email re-sent");

    format::json(())
}

fn user_agent(headers: &HeaderMap) -> Option<&str> {
    headers
        .get(header::USER_AGENT)
        .and_then(|v| v.to_str().ok())
}
