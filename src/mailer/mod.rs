//! This module defines the email-related functionality, including the `Mailer`
//! trait and its implementation, `Email` structure, and the `MailerWorker` for
//! asynchronous email processing.

mod email_sender;
mod mail;
pub mod preview;
pub mod render;
pub(crate) mod template;

use async_trait::async_trait;
#[cfg(feature = "testing")]
pub use email_sender::Deliveries;
pub use email_sender::EmailSender;
use include_dir::Dir;
pub use mail::{Mail, MailDefaults, RenderedMail, SubjectTranslator};
pub use preview::MailPreviews;
use serde::{Deserialize, Serialize};
use tracing::error;

use self::template::Template;
use super::{app::AppContext, Result};
use crate::prelude::BackgroundWorker;

pub const DEFAULT_FROM_SENDER: &str = "System <system@example.com>";

/// Default background-queue priority used when enqueuing mailer jobs. Higher
/// values are processed sooner (see [`crate::bgworker::Queue::enqueue`]).
pub const DEFAULT_MAILER_PRIORITY: i32 = 100;

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct EmailHeaders {
    pub references: Option<String>,
    pub in_reply_to: Option<String>,
    pub message_id: Option<String>,
}

/// The arguments struct for specifying email details such as sender, recipient,
/// reply-to, and locals.
#[derive(Debug, Clone, Default)]
pub struct Args {
    pub from: Option<String>,
    pub to: String,
    pub reply_to: Option<String>,
    pub locals: serde_json::Value,
    pub bcc: Option<String>,
    pub cc: Option<String>,
    pub headers: Option<EmailHeaders>,
}

/// The arguments struct for specifying email details with multiple recipients.
#[derive(Debug, Clone, Default)]
pub struct MultiArgs {
    pub from: Option<String>,
    pub to: Vec<String>,
    pub reply_to: Option<String>,
    pub locals: serde_json::Value,
    pub bcc: Vec<String>,
    pub cc: Vec<String>,
    pub headers: Option<EmailHeaders>,
}

/// The structure representing an email details.
#[derive(Serialize, Deserialize, Debug, Clone, Default)]
pub struct Email {
    /// Mailbox to `From` header
    pub from: Option<String>,
    /// Mailbox to `To` header
    pub to: String,
    /// Mailbox to `ReplyTo` header
    pub reply_to: Option<String>,
    /// Subject header to message
    pub subject: String,
    /// Plain text message
    pub text: String,
    /// HTML template
    pub html: String,
    /// BCC header to message
    pub bcc: Option<String>,
    /// CC header to message
    pub cc: Option<String>,
    /// Custom headers for the email (e.g., References, In-Reply-To, Message-ID)
    pub headers: Option<EmailHeaders>,
}

/// The structure representing an email with multiple recipients.
#[derive(Serialize, Deserialize, Debug, Clone, Default)]
pub struct MultiEmail {
    /// Mailbox to `From` header
    pub from: Option<String>,
    /// Mailboxes to `To` header
    pub to: Vec<String>,
    /// Mailbox to `ReplyTo` header
    pub reply_to: Option<String>,
    /// Subject header to message
    pub subject: String,
    /// Plain text message
    pub text: String,
    /// HTML template
    pub html: String,
    /// Mailboxes to `BCC` header
    pub bcc: Vec<String>,
    /// Mailboxes to `CC` header
    pub cc: Vec<String>,
    /// Custom headers for the email (e.g., References, In-Reply-To, Message-ID)
    pub headers: Option<EmailHeaders>,
    /// Any other headers, by name (`X-Campaign: spring`).
    #[serde(default)]
    pub extra_headers: std::collections::BTreeMap<String, String>,
}

/// The options struct for configuring the email sender.
#[derive(Debug)]
#[allow(clippy::module_name_repetitions)]
pub struct MailerOpts {
    pub from: String,
    pub reply_to: Option<String>,
    /// Background-queue priority for enqueued mailer jobs.
    pub priority: i32,
}

impl Default for MailerOpts {
    fn default() -> Self {
        Self {
            from: DEFAULT_FROM_SENDER.to_string(),
            reply_to: None,
            priority: DEFAULT_MAILER_PRIORITY,
        }
    }
}

/// The `Mailer` trait defines methods for sending emails and processing email
/// templates.
#[async_trait]
#[diagnostic::on_unimplemented(
    message = "`{Self}` does not implement `Mailer`",
    label = "this type must implement `Mailer`",
    note = "generate one with `cargo loco generate mailer <name>`; it provides the `Mailer` impl and its templates"
)]
pub trait Mailer {
    /// Returns default options for the mailer.
    #[must_use]
    fn opts() -> MailerOpts {
        MailerOpts {
            from: DEFAULT_FROM_SENDER.to_string(),
            ..Default::default()
        }
    }

    /// The sender, `Reply-To`, `Cc`, `Bcc` and headers every [`Mail`] this
    /// mailer builds starts from, as Rails' `default from: ..`. They apply on
    /// top of `mailer.defaults` in the config. Defaults to none.
    #[must_use]
    fn defaults() -> MailDefaults {
        MailDefaults::new()
    }

    /// Starts a [`Mail`] for `action`, rendered with `locals` from the
    /// templates in `<mailer>/<action>`, beginning with [`Mailer::defaults`].
    /// Set the recipients, then `deliver_later` or `deliver_now`.
    fn mail<T: serde::Serialize + Send + Sync>(
        action: impl Into<std::borrow::Cow<'static, str>>,
        locals: T,
    ) -> Mail<T>
    where
        Self: Sized,
    {
        Mail::new::<Self>(action, locals)
    }

    /// Queues an already-built email through the background worker, filling
    /// in the mailer's `from` and `reply_to` when it has none.
    ///
    /// # Errors
    /// Returns an error if enqueuing the email fails.
    async fn deliver_email(ctx: &AppContext, email: &Email) -> Result<()> {
        let opts = Self::opts();
        let mut email = email.clone();

        email.from = Some(email.from.unwrap_or_else(|| opts.from.clone()));
        email.reply_to = email.reply_to.or_else(|| opts.reply_to.clone());

        MailerWorker::perform_later_with_priority(ctx, email.clone(), Some(opts.priority)).await?;
        Ok(())
    }

    /// Sends an email to multiple recipients using the provided [`AppContext`]
    /// and email details.
    ///
    /// # Errors
    /// Returns an error if enqueuing the email fails.
    async fn mail_multi(ctx: &AppContext, email: &MultiEmail) -> Result<()> {
        let opts = Self::opts();
        let mut email = email.clone();

        email.from = Some(email.from.unwrap_or_else(|| opts.from.clone()));
        email.reply_to = email.reply_to.or_else(|| opts.reply_to.clone());

        MultiMailerWorker::perform_later(ctx, email.clone()).await?;
        Ok(())
    }

    /// Renders and sends an email using the provided [`AppContext`], template
    /// directory, and arguments.
    async fn mail_template(ctx: &AppContext, dir: &Dir<'_>, args: Args) -> Result<()> {
        Self::mail_template_with_shared(ctx, dir, &[], args).await
    }

    /// Renders and sends an email using the provided [`AppContext`], template
    /// directory, shared template directories, and arguments.
    ///
    /// This lets multiple mailers share common templates (e.g. a base HTML
    /// layout). Templates from `shared_dirs` are loaded first, then templates
    /// from the main directory, so main-directory templates can extend shared
    /// ones and override any with the same name.
    ///
    /// # Errors
    /// Returns an error if a template is missing/invalid or the send fails.
    async fn mail_template_with_shared(
        ctx: &AppContext,
        dir: &Dir<'_>,
        shared_dirs: &[&Dir<'_>],
        args: Args,
    ) -> Result<()> {
        let content = Template::new_with_shared(dir, shared_dirs)?.render(&args.locals)?;
        Self::deliver_email(
            ctx,
            &Email {
                from: args.from.clone(),
                to: args.to.clone(),
                reply_to: args.reply_to.clone(),
                subject: content.subject,
                text: content.text,
                html: content.html,
                bcc: args.bcc.clone(),
                cc: args.cc.clone(),
                headers: args.headers.clone(),
            },
        )
        .await
    }

    /// Renders and sends an email to multiple recipients using the provided
    /// [`AppContext`], template directory, and arguments.
    ///
    /// # Errors
    /// Returns an error if a template is missing/invalid or enqueuing fails.
    async fn mail_template_multi(ctx: &AppContext, dir: &Dir<'_>, args: MultiArgs) -> Result<()> {
        let content = Template::new(dir)?.render(&args.locals)?;
        Self::mail_multi(
            ctx,
            &MultiEmail {
                from: args.from.clone(),
                to: args.to.clone(),
                reply_to: args.reply_to.clone(),
                subject: content.subject,
                text: content.text,
                html: content.html,
                bcc: args.bcc.clone(),
                cc: args.cc.clone(),
                headers: args.headers.clone(),
                ..Default::default()
            },
        )
        .await
    }

    /// Sends an email **synchronously**, bypassing the background worker queue
    /// (Rails' `deliver_now`). Prefer [`Mailer::deliver_email`] (which enqueues, like
    /// `deliver_later`) unless you specifically need the send to complete inline.
    ///
    /// # Errors
    /// Returns an error if no mailer is configured or the send fails.
    async fn deliver_now(ctx: &AppContext, email: &Email) -> Result<()> {
        let opts = Self::opts();
        let mut email = email.clone();
        email.from = Some(email.from.unwrap_or_else(|| opts.from.clone()));
        email.reply_to = email.reply_to.or_else(|| opts.reply_to.clone());
        send_now(ctx, &email).await
    }

    /// Renders a template and sends it **synchronously** (see
    /// [`Mailer::deliver_now`]). The template-rendering counterpart to
    /// [`Mailer::mail_template`], which enqueues instead.
    ///
    /// # Errors
    /// Returns an error if rendering fails, no mailer is configured, or the send fails.
    async fn mail_template_now(ctx: &AppContext, dir: &Dir<'_>, args: Args) -> Result<()> {
        let content = Template::new(dir)?.render(&args.locals)?;
        Self::deliver_now(
            ctx,
            &Email {
                from: args.from.clone(),
                to: args.to.clone(),
                reply_to: args.reply_to.clone(),
                subject: content.subject,
                text: content.text,
                html: content.html,
                bcc: args.bcc.clone(),
                cc: args.cc.clone(),
                headers: args.headers.clone(),
            },
        )
        .await
    }
}

/// Sends an already-prepared email synchronously through the context's
/// configured [`EmailSender`], bypassing the background queue. Errors if no
/// mailer is configured.
async fn send_now(ctx: &AppContext, email: &Email) -> Result<()> {
    ctx.mailer.mail(email).await.inspect_err(|err| {
        error!(err = err.to_string(), "mailer error");
    })
}

/// The [`MailerWorker`] struct represents a worker responsible for asynchronous
/// email processing.
#[allow(clippy::module_name_repetitions)]
pub struct MailerWorker {
    pub ctx: AppContext,
}

/// Implementation of the [`BackgroundWorker`] trait for the [`MailerWorker`].
#[async_trait]
impl BackgroundWorker<Email> for MailerWorker {
    fn queue() -> Option<String> {
        Some("mailer".to_string())
    }

    fn build(ctx: &AppContext) -> Self {
        Self { ctx: ctx.clone() }
    }

    /// Performs the email sending operation using the provided [`AppContext`]
    /// and email details.
    async fn perform(&self, email: Email) -> crate::Result<()> {
        send_now(&self.ctx, &email).await
    }
}

/// Sends an already-prepared multi-recipient email synchronously through the
/// context's configured [`EmailSender`], bypassing the background queue. Errors
/// if no mailer is configured.
async fn send_multi_now(ctx: &AppContext, email: &MultiEmail) -> Result<()> {
    ctx.mailer.mail_multi(email).await.inspect_err(|err| {
        error!(err = err.to_string(), "mailer error");
    })
}

/// Queues a prepared multi-recipient email as a [`DeliverMailJob`].
pub(crate) async fn enqueue_multi(ctx: &AppContext, email: MultiEmail) -> Result<()> {
    <DeliverMailJob as crate::jobs::Job>::perform_later(ctx, &crate::jobs::Json(email)).await
}

/// The job behind `deliver_later`: sends one rendered mail. The framework
/// registers it at boot; an app does not list it in `Hooks::jobs`.
pub struct DeliverMailJob;

impl crate::jobs::Job for DeliverMailJob {
    type Args = crate::jobs::Json<MultiEmail>;

    fn queue() -> Option<&'static str> {
        Some("mailer")
    }

    async fn perform(ctx: &AppContext, crate::jobs::Json(email): Self::Args) -> Result<()> {
        send_multi_now(ctx, &email).await
    }
}

/// The [`MultiMailerWorker`] struct represents a worker responsible for
/// asynchronous multi-recipient email processing.
#[allow(clippy::module_name_repetitions)]
pub struct MultiMailerWorker {
    pub ctx: AppContext,
}

/// Implementation of the [`BackgroundWorker`] trait for the [`MultiMailerWorker`].
#[async_trait]
impl BackgroundWorker<MultiEmail> for MultiMailerWorker {
    fn queue() -> Option<String> {
        Some("mailer".to_string())
    }

    fn build(ctx: &AppContext) -> Self {
        Self { ctx: ctx.clone() }
    }

    /// Performs the multi-recipient email sending operation using the provided
    /// [`AppContext`] and email details.
    async fn perform(&self, email: MultiEmail) -> crate::Result<()> {
        send_multi_now(&self.ctx, &email).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TestMailer;
    impl Mailer for TestMailer {}

    #[test]
    fn mail_starts_a_mail_for_the_action() {
        let mail = TestMailer::mail("welcome", serde_json::json!({})).to("a@example.com");
        assert_eq!(mail.action(), "welcome");
        assert_eq!(mail.recipients(), ["a@example.com"]);
    }

    #[tokio::test]
    async fn deliver_now_sends_synchronously_without_worker() {
        let mut ctx = crate::tests_cfg::app::get_app_context().await;
        ctx.mailer = EmailSender::stub();

        let email = Email {
            from: None,
            to: "user1@framework.com".to_string(),
            reply_to: None,
            subject: "Subject".to_string(),
            text: "Welcome".to_string(),
            html: "<html><body>Welcome</body></html>".to_string(),
            bcc: None,
            cc: None,
            headers: None,
        };

        TestMailer::deliver_now(&ctx, &email)
            .await
            .expect("deliver_now should succeed");

        let deliveries = ctx.mailer.deliveries();
        assert_eq!(deliveries.count, 1);
    }

    #[tokio::test]
    async fn deliver_now_errors_when_no_mailer_configured() {
        let ctx = crate::tests_cfg::app::get_app_context().await;
        assert!(!ctx.mailer.is_configured());

        let email = Email {
            from: None,
            to: "user1@framework.com".to_string(),
            reply_to: None,
            subject: "Subject".to_string(),
            text: "Welcome".to_string(),
            html: "<html><body>Welcome</body></html>".to_string(),
            bcc: None,
            cc: None,
            headers: None,
        };

        let err = TestMailer::deliver_now(&ctx, &email)
            .await
            .expect_err("deliver_now should error without a configured mailer");
        assert_eq!(
            err.to_string(),
            "attempting to send email but no email sender configured"
        );
    }
}
