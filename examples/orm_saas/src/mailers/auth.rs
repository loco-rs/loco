// auth mailer
#![allow(non_upper_case_globals)]

use loco_rs::prelude::*;
use serde_json::json;

// Links to `controllers::auth` handlers: `loco new` generates this mailer and
// the auth controller together (both come with a database), so the two go or
// stay as a pair.
use crate::{
    controllers,
    jobs::auth_mail_jobs::{MagicLinkMailJob, ResetMailJob, WelcomeMailJob},
    models::users::User,
    settings::AppSettings,
};

static welcome: Dir<'_> = include_dir!("src/mailers/auth/welcome");
static forgot: Dir<'_> = include_dir!("src/mailers/auth/forgot");
static magic_link: Dir<'_> = include_dir!("src/mailers/auth/magic_link");

#[allow(clippy::module_name_repetitions)]
pub struct AuthMailer {}
impl Mailer for AuthMailer {}
/// Each `send_*` queues a job that holds the user's id. The mail, with the
/// token in it, is built by the matching `deliver_*` when the job runs.
impl AuthMailer {
    /// Queues the welcome email of the given user
    ///
    /// # Errors
    ///
    /// When the job cannot be queued
    pub async fn send_welcome(ctx: &AppContext, user: &User) -> Result<()> {
        WelcomeMailJob::perform_later(ctx, user).await?;
        Ok(())
    }

    /// Sends the welcome email, with the link that verifies the address
    ///
    /// # Errors
    ///
    /// When email sending is failed
    pub async fn deliver_welcome(ctx: &AppContext, user: &User) -> Result<()> {
        // Parsed once at boot (`Hooks::after_context`); this is an `Arc` clone.
        let settings = ctx.settings::<AppSettings>()?;
        // Built from the route itself: moving or renaming `auth::verify`
        // cannot leave a dead link in the mail.
        let verify_url = match &user.email_verification_token {
            Some(token) => ctx.url_for(controllers::auth::verify, token.as_str())?,
            None => String::new(),
        };
        Self::mail_template_now(
            ctx,
            &welcome,
            mailer::Args {
                to: user.email.clone(),
                locals: json!({
                  "name": user.name,
                  "verifyUrl": verify_url,
                  "supportEmail": settings.support_email
                }),
                ..Default::default()
            },
        )
        .await?;

        Ok(())
    }

    /// Queues the forgot password email
    ///
    /// # Errors
    ///
    /// When the job cannot be queued
    pub async fn forgot_password(ctx: &AppContext, user: &User) -> Result<()> {
        ResetMailJob::perform_later(ctx, user).await?;
        Ok(())
    }

    /// Sends the forgot password email
    ///
    /// # Errors
    ///
    /// When email sending is failed
    pub async fn deliver_forgot_password(ctx: &AppContext, user: &User) -> Result<()> {
        Self::mail_template_now(
            ctx,
            &forgot,
            mailer::Args {
                to: user.email.clone(),
                locals: json!({
                  "name": user.name,
                  "resetToken": user.reset_token,
                  "host": ctx.config.server.full_url()
                }),
                ..Default::default()
            },
        )
        .await?;

        Ok(())
    }

    /// Queues a magic link authentication email to the user.
    ///
    /// # Errors
    ///
    /// When the job cannot be queued
    pub async fn send_magic_link(ctx: &AppContext, user: &User) -> Result<()> {
        MagicLinkMailJob::perform_later(ctx, user).await?;
        Ok(())
    }

    /// Sends the magic link authentication email.
    ///
    /// # Errors
    ///
    /// When email sending is failed
    pub async fn deliver_magic_link(ctx: &AppContext, user: &User) -> Result<()> {
        let token = user
            .magic_link_token
            .as_deref()
            .ok_or_else(|| Error::string("the user model not contains magic link token"))?;
        let magic_link_url = ctx.url_for(controllers::auth::magic_link_verify, token)?;
        Self::mail_template_now(
            ctx,
            &magic_link,
            mailer::Args {
                to: user.email.clone(),
                locals: json!({
                  "name": user.name,
                  "magicLinkUrl": magic_link_url
                }),
                ..Default::default()
            },
        )
        .await?;

        Ok(())
    }
}
