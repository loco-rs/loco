//! A mail as a value: [`Mail<T>`] is built by a mailer method, carries typed
//! locals for its templates, and is sent with [`Mail::deliver_later`] or
//! [`Mail::deliver_now`]. [`MailDefaults`] are what a mailer sets for every
//! mail it builds, as Rails' `default from: ..`.

use std::{borrow::Cow, collections::BTreeMap};

use serde::Serialize;

use super::{render, DeliverMailJob, MultiEmail, DEFAULT_FROM_SENDER};
use crate::{
    app::AppContext,
    config::{MailerDefaults, MailerLayout},
    jobs::{Job, Json},
    Error, Result,
};

/// The layout a mail is wrapped in when nothing says otherwise.
pub const DEFAULT_LAYOUT: &str = "mailer";

/// Which layout wraps a mail's templates.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
enum Layout {
    /// Not said: the layer below decides, and the last resort is
    /// [`DEFAULT_LAYOUT`].
    #[default]
    Inherit,
    /// `layouts/<name>.html.tera` and `layouts/<name>.text.tera`.
    Named(String),
    /// No layout.
    Off,
}

/// Values a mailer applies to every mail it builds, returned by
/// [`Mailer::defaults`](super::Mailer::defaults).
///
/// Values stack as in Rails: `mailer.defaults` in the config, then the
/// mailer's `defaults()`, then the call building the mail; a later value
/// wins. Recipients in `cc` and `bcc` are added to, not replaced.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MailDefaults {
    from: Option<String>,
    reply_to: Option<String>,
    cc: Vec<String>,
    bcc: Vec<String>,
    headers: BTreeMap<String, String>,
    layout: Layout,
}

impl MailDefaults {
    /// No defaults: every field is taken from the config or the call.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The sender, e.g. `"Blog <notify@blog.example>"`.
    #[must_use]
    pub fn from(mut self, from: impl Into<String>) -> Self {
        self.from = Some(from.into());
        self
    }

    /// The `Reply-To` address.
    #[must_use]
    pub fn reply_to(mut self, reply_to: impl Into<String>) -> Self {
        self.reply_to = Some(reply_to.into());
        self
    }

    /// Adds a `Cc` recipient.
    #[must_use]
    pub fn cc(mut self, cc: impl Into<String>) -> Self {
        self.cc.push(cc.into());
        self
    }

    /// Adds a `Bcc` recipient.
    #[must_use]
    pub fn bcc(mut self, bcc: impl Into<String>) -> Self {
        self.bcc.push(bcc.into());
        self
    }

    /// Sets a header on every mail; a later value for the same name wins.
    #[must_use]
    pub fn header(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.headers.insert(name.into(), value.into());
        self
    }

    /// Wraps every mail in `layouts/<name>.html.tera` and
    /// `layouts/<name>.text.tera` (Rails' `layout "mailer"`). A template that
    /// already `{% extends %}` something is left as it is.
    #[must_use]
    pub fn layout(mut self, name: impl Into<String>) -> Self {
        self.layout = Layout::Named(name.into());
        self
    }

    /// Sends the mail without a layout.
    #[must_use]
    pub fn no_layout(mut self) -> Self {
        self.layout = Layout::Off;
        self
    }

    /// The layout's name: `None` when the mail has none.
    #[must_use]
    pub fn layout_name(&self) -> Option<&str> {
        match &self.layout {
            Layout::Inherit => Some(DEFAULT_LAYOUT),
            Layout::Named(name) => Some(name),
            Layout::Off => None,
        }
    }

    /// `self` with `over` applied on top: a value set in `over` wins, and
    /// recipients and headers are added to.
    #[must_use]
    pub fn merged_with(mut self, over: &Self) -> Self {
        if over.from.is_some() {
            self.from.clone_from(&over.from);
        }
        if over.reply_to.is_some() {
            self.reply_to.clone_from(&over.reply_to);
        }
        self.cc.extend(over.cc.iter().cloned());
        self.bcc.extend(over.bcc.iter().cloned());
        self.headers
            .extend(over.headers.iter().map(|(k, v)| (k.clone(), v.clone())));
        if over.layout != Layout::Inherit {
            self.layout.clone_from(&over.layout);
        }
        self
    }

    /// The sender, if set.
    #[must_use]
    pub fn from_address(&self) -> Option<&str> {
        self.from.as_deref()
    }

    /// The `Reply-To` address, if set.
    #[must_use]
    pub fn reply_to_address(&self) -> Option<&str> {
        self.reply_to.as_deref()
    }

    /// The `Cc` recipients.
    #[must_use]
    pub fn cc_addresses(&self) -> &[String] {
        &self.cc
    }

    /// The `Bcc` recipients.
    #[must_use]
    pub fn bcc_addresses(&self) -> &[String] {
        &self.bcc
    }

    /// The headers.
    #[must_use]
    pub fn headers(&self) -> &BTreeMap<String, String> {
        &self.headers
    }
}

impl From<&MailerDefaults> for MailDefaults {
    fn from(config: &MailerDefaults) -> Self {
        Self {
            from: config.from.clone(),
            reply_to: config.reply_to.clone(),
            cc: config.cc.clone(),
            bcc: config.bcc.clone(),
            headers: config.headers.clone(),
            layout: match &config.layout {
                None | Some(MailerLayout::Enabled(true)) => Layout::Inherit,
                Some(MailerLayout::Enabled(false)) => Layout::Off,
                Some(MailerLayout::Named(name)) => Layout::Named(name.clone()),
            },
        }
    }
}

/// A mail with its templates rendered and every default applied, as it goes
/// to the transport.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenderedMail {
    /// The sender, `None` for the framework's default sender.
    pub from: Option<String>,
    /// The `Reply-To` address.
    pub reply_to: Option<String>,
    /// `To` recipients.
    pub to: Vec<String>,
    /// `Cc` recipients.
    pub cc: Vec<String>,
    /// `Bcc` recipients.
    pub bcc: Vec<String>,
    /// Extra headers, by name.
    pub headers: BTreeMap<String, String>,
    /// The subject.
    pub subject: String,
    /// The `text` part, if the mail has a text template.
    pub text: Option<String>,
    /// The `html` part, if the mail has an html template.
    pub html: Option<String>,
}

impl RenderedMail {
    pub(super) fn into_email(self) -> MultiEmail {
        MultiEmail {
            from: Some(self.from.unwrap_or_else(|| DEFAULT_FROM_SENDER.to_string())),
            to: self.to,
            reply_to: self.reply_to,
            subject: self.subject,
            text: self.text.unwrap_or_default(),
            html: self.html.unwrap_or_default(),
            bcc: self.bcc,
            cc: self.cc,
            headers: None,
            extra_headers: self.headers,
        }
    }
}

/// Looks a translation up by key (`post_mailer.updated.subject`), given the
/// mail's locals for interpolation. Returns `None` when there is no such key.
///
/// Put one in the app's shared store, for example from `after_context`, to
/// have mail subjects translated:
///
/// ```rust,ignore (needs an app)
/// ctx.shared_store.insert(SubjectTranslator::new(|key, locals| {
///     bundle.lookup(key, locals)
/// }));
/// ```
#[derive(Clone)]
pub struct SubjectTranslator(std::sync::Arc<Lookup>);

type Lookup = dyn Fn(&str, &serde_json::Value) -> Option<String> + Send + Sync;

impl SubjectTranslator {
    /// Wraps a lookup function.
    pub fn new(
        lookup: impl Fn(&str, &serde_json::Value) -> Option<String> + Send + Sync + 'static,
    ) -> Self {
        Self(std::sync::Arc::new(lookup))
    }
}

impl std::fmt::Debug for SubjectTranslator {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("SubjectTranslator")
    }
}

fn translated_subject(
    ctx: &AppContext,
    mailer: &str,
    action: &str,
    locals: &serde_json::Value,
) -> Option<String> {
    let translator = ctx.shared_store.get::<SubjectTranslator>()?;
    (translator.0)(&format!("{mailer}.{action}.subject"), locals)
}

/// One mail, built by a mailer method and not yet sent.
///
/// `T` is the locals struct its templates render with. The templates are
/// found by mailer and action name (`post_mailer/updated.html.tera` and
/// `post_mailer/updated.text.tera`). With no [`Mail::subject`], the subject is
/// the translation `<mailer>.<action>.subject`, else the action name
/// humanized ("Updated").
///
/// Sending a mail records it in [`EmailSender::deliveries`](super::EmailSender)
/// under the test transport, as Rails' `ActionMailer::Base.deliveries`.
#[derive(Debug, Clone)]
#[must_use = "a mail does nothing until `deliver_later` or `deliver_now` is called"]
pub struct Mail<T> {
    mailer: String,
    action: Cow<'static, str>,
    locals: T,
    defaults: MailDefaults,
    to: Vec<String>,
    subject: Option<String>,
    /// Of the job that `deliver_later` queues.
    priority: i32,
}

impl<T: Serialize + Send + Sync> Mail<T> {
    /// A mail from mailer `M` for `action`, rendered with `locals`, starting
    /// from `M::defaults()`.
    pub fn new<M: super::Mailer + ?Sized>(action: impl Into<Cow<'static, str>>, locals: T) -> Self {
        Self {
            mailer: mailer_name::<M>(),
            action: action.into(),
            locals,
            defaults: M::defaults(),
            to: Vec::new(),
            subject: None,
            priority: M::opts().priority,
        }
    }

    /// Adds a `To` recipient.
    pub fn to(mut self, to: impl Into<String>) -> Self {
        self.to.push(to.into());
        self
    }

    /// Adds a `Cc` recipient.
    pub fn cc(mut self, cc: impl Into<String>) -> Self {
        self.defaults = self.defaults.cc(cc);
        self
    }

    /// Adds a `Bcc` recipient.
    pub fn bcc(mut self, bcc: impl Into<String>) -> Self {
        self.defaults = self.defaults.bcc(bcc);
        self
    }

    /// Overrides the sender.
    pub fn from(mut self, from: impl Into<String>) -> Self {
        self.defaults = self.defaults.from(from);
        self
    }

    /// Overrides the `Reply-To` address.
    pub fn reply_to(mut self, reply_to: impl Into<String>) -> Self {
        self.defaults = self.defaults.reply_to(reply_to);
        self
    }

    /// Sets a header.
    pub fn header(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.defaults = self.defaults.header(name, value);
        self
    }

    /// Wraps this mail in another layout.
    pub fn layout(mut self, name: impl Into<String>) -> Self {
        self.defaults = self.defaults.layout(name);
        self
    }

    /// Sends this mail without a layout.
    pub fn no_layout(mut self) -> Self {
        self.defaults = self.defaults.no_layout();
        self
    }

    /// Sets the subject instead of looking it up.
    pub fn subject(mut self, subject: impl Into<String>) -> Self {
        self.subject = Some(subject.into());
        self
    }

    /// The mailer's name in snake case, e.g. `post_mailer`.
    #[must_use]
    pub fn mailer(&self) -> &str {
        &self.mailer
    }

    /// The action, e.g. `updated`.
    #[must_use]
    pub fn action(&self) -> &str {
        &self.action
    }

    /// The template locals.
    #[must_use]
    pub fn locals(&self) -> &T {
        &self.locals
    }

    /// The `To` recipients.
    #[must_use]
    pub fn recipients(&self) -> &[String] {
        &self.to
    }

    /// The subject set with [`Mail::subject`], if any.
    #[must_use]
    pub fn subject_override(&self) -> Option<&str> {
        self.subject.as_deref()
    }

    /// The sender, `Reply-To`, `Cc`, `Bcc` and headers this mail carries.
    #[must_use]
    pub fn options(&self) -> &MailDefaults {
        &self.defaults
    }

    /// Renders the templates and applies the defaults: `mailer.defaults` in
    /// the config, then the mailer's `defaults()`, then what the call set.
    /// Nothing is sent.
    ///
    /// # Errors
    /// Fails when the locals are not a struct or map, a template is missing,
    /// or one fails to render.
    pub fn render(&self, ctx: &AppContext) -> Result<RenderedMail> {
        let configured = ctx
            .config
            .mailer
            .as_ref()
            .map(|mailer| <MailDefaults as From<&MailerDefaults>>::from(&mailer.defaults))
            .unwrap_or_default();
        let options = configured.merged_with(&self.defaults);

        let locals = serde_json::to_value(&self.locals)?;
        if !locals.is_object() {
            return Err(Error::Message(format!(
                "{}#{}: locals must be a struct or a map",
                self.mailer, self.action
            )));
        }
        let parts = render::render(&self.mailer, &self.action, options.layout_name(), &locals)?;

        Ok(RenderedMail {
            from: options.from,
            reply_to: options.reply_to,
            to: self.to.clone(),
            cc: options.cc,
            bcc: options.bcc,
            headers: options.headers,
            subject: self
                .subject
                .clone()
                .or_else(|| translated_subject(ctx, &self.mailer, &self.action, &locals))
                .unwrap_or_else(|| humanize(&self.action)),
            text: parts.text,
            html: parts.html,
        })
    }

    /// Renders the mail and queues it as a job; a worker
    /// delivers it. Where the queue runs inline (the test environment), the
    /// mail is in `deliveries()` when this returns.
    ///
    /// # Errors
    /// Fails if rendering or queueing fails, or the mail has no recipient.
    pub async fn deliver_later(self, ctx: &AppContext) -> Result<()> {
        let email = self.checked(ctx)?;
        self.enqueue(ctx, email).await
    }

    pub(crate) async fn enqueue(&self, ctx: &AppContext, email: MultiEmail) -> Result<()> {
        DeliverMailJob::set()
            .priority(self.priority)
            .perform_later(ctx, &Json(email))
            .await?;
        Ok(())
    }

    /// Renders the mail and sends it before returning.
    ///
    /// # Errors
    /// Fails if rendering or sending fails, the mail has no recipient, or no
    /// mailer is configured.
    pub async fn deliver_now(self, ctx: &AppContext) -> Result<()> {
        let email = self.checked(ctx)?;
        super::send_multi_now(ctx, &email).await
    }

    fn checked(&self, ctx: &AppContext) -> Result<MultiEmail> {
        if self.to.is_empty() {
            return Err(Error::Message(format!(
                "{}#{}: the mail has no recipient; add one with `.to(..)`",
                self.mailer, self.action
            )));
        }
        Ok(self.render(ctx)?.into_email())
    }
}

/// Rails' `humanize` on an action name: `password_reset` becomes
/// `Password reset`.
fn humanize(action: &str) -> String {
    let spaced = action.replace('_', " ");
    let mut chars = spaced.trim().chars();
    chars.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(chars).collect()
    })
}

/// `crate::mailers::post_mailer::PostMailer` becomes `post_mailer`.
fn mailer_name<M: ?Sized>() -> String {
    let full = std::any::type_name::<M>();
    let last = full.rsplit("::").next().unwrap_or(full);
    heck::ToSnakeCase::to_snake_case(last)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mailer::Mailer;

    struct PostMailer;

    impl Mailer for PostMailer {
        fn defaults() -> MailDefaults {
            MailDefaults::new()
                .from("Blog <notify@blog.example>")
                .reply_to("support@blog.example")
        }
    }

    #[derive(Serialize)]
    struct Updated {
        title: String,
    }

    #[test]
    fn a_mail_starts_from_the_mailer_defaults() {
        let mail = Mail::new::<PostMailer>(
            "updated",
            Updated {
                title: "Hello".into(),
            },
        )
        .to("ann@example.com")
        .cc("bob@example.com")
        .subject("Hello was updated");

        assert_eq!(mail.mailer(), "post_mailer");
        assert_eq!(mail.action(), "updated");
        assert_eq!(mail.locals().title, "Hello");
        assert_eq!(mail.recipients(), ["ann@example.com"]);
        assert_eq!(mail.subject_override(), Some("Hello was updated"));
        assert_eq!(
            mail.options().from_address(),
            Some("Blog <notify@blog.example>")
        );
        assert_eq!(
            mail.options().reply_to_address(),
            Some("support@blog.example")
        );
        assert_eq!(mail.options().cc_addresses(), ["bob@example.com"]);
    }

    #[test]
    fn a_later_value_wins() {
        let d = MailDefaults::new()
            .from("a@example.com")
            .from("b@example.com")
            .header("X-A", "1")
            .header("X-A", "2");
        assert_eq!(d.from_address(), Some("b@example.com"));
        assert_eq!(d.headers().get("X-A").map(String::as_str), Some("2"));
    }

    #[test]
    fn config_then_mailer_then_call() {
        let config = MailDefaults::new()
            .from("config@example.com")
            .reply_to("config-reply@example.com")
            .cc("audit@example.com");
        let mailer = MailDefaults::new()
            .from("mailer@example.com")
            .cc("ann@example.com");
        let merged = config.merged_with(&mailer);
        assert_eq!(merged.from_address(), Some("mailer@example.com"));
        assert_eq!(merged.reply_to_address(), Some("config-reply@example.com"));
        assert_eq!(
            merged.cc_addresses(),
            ["audit@example.com", "ann@example.com"]
        );
    }

    #[test]
    fn layouts_default_to_mailer_and_can_be_switched_off() {
        assert_eq!(MailDefaults::new().layout_name(), Some(DEFAULT_LAYOUT));
        assert_eq!(MailDefaults::new().no_layout().layout_name(), None);
        assert_eq!(
            MailDefaults::new().layout("promo").layout_name(),
            Some("promo")
        );
    }

    #[tokio::test]
    async fn a_rendered_text_only_mail_is_delivered_single_part() {
        let sender = crate::mailer::EmailSender::stub();
        let rendered = RenderedMail {
            from: None,
            reply_to: None,
            to: vec!["ann@example.com".into()],
            cc: vec![],
            bcc: vec![],
            headers: BTreeMap::from([("X-Tag".to_string(), "welcome".to_string())]),
            subject: "Hi".into(),
            text: Some("hello".into()),
            html: None,
        };
        sender.mail_multi(&rendered.into_email()).await.unwrap();
        let deliveries = sender.deliveries();
        assert_eq!(deliveries.count, 1);
        assert!(deliveries.messages[0].contains("X-Tag: welcome"));
        assert!(!deliveries.messages[0].contains("text/html"));
    }

    #[tokio::test]
    async fn the_subject_comes_from_the_translator_then_the_action() {
        let ctx = crate::tests_cfg::app::get_app_context().await;
        assert_eq!(
            translated_subject(&ctx, "post_mailer", "updated", &serde_json::json!({})),
            None
        );
        ctx.shared_store
            .insert(SubjectTranslator::new(|key, locals| {
                (key == "post_mailer.updated.subject")
                    .then(|| format!("{} changed", locals["title"].as_str().unwrap_or("?")))
            }));
        assert_eq!(
            translated_subject(
                &ctx,
                "post_mailer",
                "updated",
                &serde_json::json!({"title": "Hi"})
            ),
            Some("Hi changed".to_string())
        );
        assert_eq!(
            translated_subject(&ctx, "post_mailer", "other", &serde_json::json!({})),
            None
        );
    }

    #[tokio::test]
    async fn deliver_later_runs_inline_under_the_test_mode() {
        let mut ctx = crate::tests_cfg::app::get_app_context().await;
        ctx.mailer = crate::mailer::EmailSender::stub();
        let rendered = RenderedMail {
            from: None,
            reply_to: None,
            to: vec!["ann@example.com".into()],
            cc: vec![],
            bcc: vec![],
            headers: BTreeMap::new(),
            subject: "Hi".into(),
            text: Some("hello".into()),
            html: None,
        };
        Mail::new::<PostMailer>("updated", serde_json::json!({}))
            .enqueue(&ctx, rendered.into_email())
            .await
            .unwrap();
        assert_eq!(ctx.mailer.deliveries().count, 1);
    }
}
