//! A mail as a value: [`Mail<T>`] is built by a mailer method, carries typed
//! locals for its templates, and is sent with [`Mail::deliver_later`] or
//! [`Mail::deliver_now`]. [`MailDefaults`] are what a mailer sets for every
//! mail it builds, as Rails' `default from: ..`.

use std::{borrow::Cow, collections::BTreeMap};

use serde::Serialize;

use crate::{app::AppContext, Error, Result};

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

    /// Renders the mail and queues it on the background queue; the job
    /// delivers it. In the test environment the queue runs inline, so the mail
    /// is in `deliveries()` when this returns.
    ///
    /// # Errors
    /// Fails if rendering or queueing fails. Not available yet: always
    /// returns an error.
    pub async fn deliver_later(self, ctx: &AppContext) -> Result<()> {
        let _ = ctx;
        Err(self.unavailable("deliver_later"))
    }

    /// Renders the mail and sends it before returning.
    ///
    /// # Errors
    /// Fails if rendering or sending fails. Not available yet: always
    /// returns an error.
    pub async fn deliver_now(self, ctx: &AppContext) -> Result<()> {
        let _ = ctx;
        Err(self.unavailable("deliver_now"))
    }

    fn unavailable(&self, method: &str) -> Error {
        Error::Message(format!(
            "{}#{}: Mail::{method} is not available yet",
            self.mailer, self.action
        ))
    }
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
}
