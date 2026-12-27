//! This module defines an [`EmailSender`] responsible for sending emails using
//! either the SMTP protocol. It includes an asynchronous method `mail` for
//! sending emails with options like sender, recipient, subject, and content.

use lettre::{
    message::{header, MultiPart, SinglePart},
    transport::smtp::{authentication::Credentials, extension::ClientId},
    AsyncTransport, Message, Tokio1Executor, Transport,
};
use tracing::error;

use super::{Email, MultiEmail, Result, DEFAULT_FROM_SENDER};
use tracing::Instrument as _;

use crate::instrumentation;
use crate::{config, errors::Error};

/// An enumeration representing the possible transport methods for sending
/// emails.
#[derive(Clone, Debug)]
pub enum EmailTransport {
    /// SMTP (Simple Mail Transfer Protocol) transport.
    Smtp(lettre::AsyncSmtpTransport<lettre::Tokio1Executor>),
    /// Test/stub transport for testing purposes.
    Test(lettre::transport::stub::StubTransport),
    /// No transport is configured: sending fails.
    Unconfigured,
}

/// A structure representing the email sender, encapsulating the chosen
/// transport method.
#[derive(Clone, Debug)]
pub struct EmailSender {
    pub transport: EmailTransport,
}

/// The mails sent so far under the test transport, as Rails'
/// `ActionMailer::Base.deliveries`. Read it in a test with
/// `ctx.mailer.deliveries()`; any other transport reports none.
#[derive(Default, Debug)]
pub struct Deliveries {
    /// How many mails were sent.
    pub count: usize,
    /// Each mail as sent, in order: the raw message, headers included.
    pub messages: Vec<String>,
}

/// How long sending a mail of `bytes` may take. The transport limits only the
/// connecting, so a server that stops answering would hold the job forever.
const fn time_to_send(bytes: usize) -> std::time::Duration {
    std::time::Duration::from_secs(60 + bytes as u64 / 100_000)
}

impl EmailSender {
    /// Creates a new `EmailSender` using the SMTP transport method based on the
    /// provided SMTP configuration.
    ///
    /// # Errors
    ///
    /// when could not initialize SMTP transport
    pub fn smtp(config: &config::SmtpMailer) -> Result<Self> {
        let host = &config.host;
        let mut email_builder = match config.tls_mode() {
            // Cleartext, then STARTTLS (port 587); refused when the server has none.
            config::MailerTls::Starttls => {
                lettre::AsyncSmtpTransport::<Tokio1Executor>::starttls_relay(host)
                    .map_err(|error| {
                        error!(err.msg = %error, err.detail = ?error, "smtp_init_error");
                        error
                    })?
                    .port(config.port)
            }
            // Implicit TLS — encrypted from the first byte (SMTPS, port 465).
            config::MailerTls::Implicit => {
                lettre::AsyncSmtpTransport::<Tokio1Executor>::relay(host)
                    .map_err(|error| {
                        error!(err.msg = %error, err.detail = ?error, "smtp_init_error");
                        error
                    })?
                    .port(config.port)
            }
            // Cleartext (no TLS).
            config::MailerTls::None => {
                lettre::AsyncSmtpTransport::<Tokio1Executor>::builder_dangerous(host)
                    .port(config.port)
            }
        };

        if let Some(auth) = config.auth.as_ref() {
            email_builder = email_builder
                .credentials(Credentials::new(auth.user.clone(), auth.password.clone()));
        }

        if let Some(hello_name) = config.hello_name.as_ref() {
            email_builder = email_builder.hello_name(ClientId::Domain(hello_name.clone()));
        }

        Ok(Self {
            transport: EmailTransport::Smtp(email_builder.build()),
        })
    }

    /// A sender with no transport, what an app without a `mailer:` config
    /// block has. Every send fails.
    #[must_use]
    pub const fn unconfigured() -> Self {
        Self {
            transport: EmailTransport::Unconfigured,
        }
    }

    /// Whether a transport is set up.
    #[must_use]
    pub const fn is_configured(&self) -> bool {
        !matches!(self.transport, EmailTransport::Unconfigured)
    }

    #[must_use]
    pub fn stub() -> Self {
        Self {
            transport: EmailTransport::Test(lettre::transport::stub::StubTransport::new_ok()),
        }
    }

    /// How many mails the test transport has taken; none for any other.
    #[cfg(feature = "console")]
    pub(crate) fn taken(&self) -> usize {
        match &self.transport {
            EmailTransport::Test(stub) => stub.messages().len(),
            _ => 0,
        }
    }

    #[must_use]
    pub fn deliveries(&self) -> Deliveries {
        if let EmailTransport::Test(stub) = &self.transport {
            return Deliveries {
                count: stub.messages().len(),
                messages: stub
                    .messages()
                    .iter()
                    .map(|(_, content)| content.clone())
                    .collect(),
            };
        }

        Deliveries::default()
    }

    /// Sends an email using the configured transport method.
    ///
    /// # Errors
    ///
    /// When email doesn't send successfully or has an error to build the
    /// message
    pub async fn mail(&self, email: &Email) -> Result<()> {
        let started = std::time::Instant::now();
        self.deliver(email)
            .instrument(tracing::info_span!(target: "loco_rs::span", "deliver.mailer", otel.kind = "client"))
            .await?;
        instrumentation::mail_delivered(&email.subject, started);
        Ok(())
    }

    async fn deliver(&self, email: &Email) -> Result<()> {
        let content = MultiPart::alternative_plain_html(email.text.clone(), email.html.clone());
        let mut builder = Message::builder()
            .from(
                email
                    .from
                    .clone()
                    .unwrap_or_else(|| DEFAULT_FROM_SENDER.to_string())
                    .parse()?,
            )
            .to(email.to.parse()?);

        if let Some(bcc) = &email.bcc {
            builder = builder.bcc(bcc.parse()?);
        }

        if let Some(cc) = &email.cc {
            builder = builder.cc(cc.parse()?);
        }

        if let Some(reply_to) = &email.reply_to {
            builder = builder.reply_to(reply_to.parse()?);
        }

        if let Some(headers) = &email.headers {
            if let Some(references) = &headers.references {
                builder = builder.header(header::References::from(references.clone()));
            }
            if let Some(in_reply_to) = &headers.in_reply_to {
                builder = builder.header(header::InReplyTo::from(in_reply_to.clone()));
            }
            if let Some(message_id) = &headers.message_id {
                builder = builder.header(header::MessageId::from(message_id.clone()));
            }
        }

        let msg = builder
            .subject(email.subject.clone())
            .multipart(content)
            .map_err(|error| {
                error!(err.msg = %error, err.detail = ?error, "email_building_error");
                error
            })?;

        self.send(msg).await
    }

    /// Sends an email with multiple recipients using the configured transport
    /// method.
    ///
    /// # Errors
    ///
    /// When email doesn't send successfully or has an error to build the
    /// message
    pub async fn mail_multi(&self, email: &MultiEmail) -> Result<()> {
        let started = std::time::Instant::now();
        self.deliver_multi(email)
            .instrument(tracing::info_span!(target: "loco_rs::span", "deliver.mailer", otel.kind = "client"))
            .await?;
        instrumentation::mail_delivered(&email.subject, started);
        Ok(())
    }

    async fn deliver_multi(&self, email: &MultiEmail) -> Result<()> {
        let content = match (email.text.is_empty(), email.html.is_empty()) {
            (false, false) | (true, true) => {
                MultiPart::alternative_plain_html(email.text.clone(), email.html.clone())
            }
            (false, true) => MultiPart::mixed().singlepart(SinglePart::plain(email.text.clone())),
            (true, false) => MultiPart::mixed().singlepart(SinglePart::html(email.html.clone())),
        };
        let mut builder = Message::builder().from(
            email
                .from
                .clone()
                .unwrap_or_else(|| DEFAULT_FROM_SENDER.to_string())
                .parse()?,
        );

        for to in &email.to {
            builder = builder.to(to.parse()?);
        }

        for bcc in &email.bcc {
            builder = builder.bcc(bcc.parse()?);
        }

        for cc in &email.cc {
            builder = builder.cc(cc.parse()?);
        }

        if let Some(reply_to) = &email.reply_to {
            builder = builder.reply_to(reply_to.parse()?);
        }

        if let Some(headers) = &email.headers {
            if let Some(references) = &headers.references {
                builder = builder.header(header::References::from(references.clone()));
            }
            if let Some(in_reply_to) = &headers.in_reply_to {
                builder = builder.header(header::InReplyTo::from(in_reply_to.clone()));
            }
            if let Some(message_id) = &headers.message_id {
                builder = builder.header(header::MessageId::from(message_id.clone()));
            }
        }

        let mut msg = builder
            .subject(email.subject.clone())
            .multipart(content)
            .map_err(|error| {
                error!(err.msg = %error, err.detail = ?error, "email_building_error");
                error
            })?;

        for (name, value) in &email.extra_headers {
            let name = header::HeaderName::new_from_ascii(name.clone())
                .map_err(|e| Error::Message(format!("invalid header name `{name}`: {e}")))?;
            msg.headers_mut()
                .insert_raw(header::HeaderValue::new(name, value.clone()));
        }

        self.send(msg).await
    }

    /// Sends a pre-built message using the configured transport method.
    async fn send(&self, msg: lettre::Message) -> Result<()> {
        match &self.transport {
            EmailTransport::Smtp(xp) => {
                #[cfg(all(feature = "console", loco_db))]
                if let Some(refused) = crate::console::held().and_then(crate::console::Held::mail) {
                    return Err(refused);
                }
                let raw = msg.formatted();
                let limit = time_to_send(raw.len());
                tokio::time::timeout(limit, xp.send_raw(msg.envelope(), &raw))
                    .await
                    .map_err(|_| {
                        Error::Message(format!(
                            "sending email error: the mail server did not take the mail within {} \
                             seconds",
                            limit.as_secs()
                        ))
                    })??;
            }
            EmailTransport::Test(xp) => {
                xp.send(&msg)
                    .map_err(|e| Error::Message(format!("sending email error: {e}")))?;
            }
            EmailTransport::Unconfigured => {
                return Err(Error::Message(
                    "attempting to send email but no email sender configured: set `mailer.smtp` \
                     with `enable: true` in config/<env>.yaml, or `mailer.stub: true` in a test"
                        .to_string(),
                ));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {

    use insta::{assert_debug_snapshot, with_settings};
    use lettre::transport::stub::StubTransport;

    use super::*;

    /// The random boundary between the parts of a mail, where it is named and where it stands.
    const BOUNDARY: &str = r#"(boundary=\\"|--)[0-9A-Za-z_-]{40}"#;

    #[test]
    fn smtp_builds_for_each_tls_mode() {
        use crate::config::{MailerTls, SmtpMailer};

        let cfg = |tls: Option<MailerTls>, secure: Option<bool>| SmtpMailer {
            enable: true,
            host: "smtp.example.com".to_string(),
            port: 465,
            secure,
            tls,
            auth: None,
            hello_name: None,
        };

        // Every TLS mode builds a transport.
        assert!(EmailSender::smtp(&cfg(Some(MailerTls::Starttls), None)).is_ok());
        assert!(EmailSender::smtp(&cfg(Some(MailerTls::Implicit), None)).is_ok());
        assert!(EmailSender::smtp(&cfg(Some(MailerTls::None), None)).is_ok());

        // Nothing said: encrypted.
        assert_eq!(cfg(None, None).tls_mode(), MailerTls::Starttls);

        // The deprecated `secure` counts when `tls` is unset.
        assert_eq!(cfg(None, Some(true)).tls_mode(), MailerTls::Starttls);
        assert_eq!(cfg(None, Some(false)).tls_mode(), MailerTls::None);
        assert!(EmailSender::smtp(&cfg(None, Some(true))).is_ok());

        // Explicit `tls` takes precedence over `secure`.
        assert_eq!(
            cfg(Some(MailerTls::Implicit), Some(false)).tls_mode(),
            MailerTls::Implicit
        );
    }

    #[tokio::test]
    async fn a_mail_server_that_never_answers_is_an_error() {
        let server = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("a listener");
        let sender = EmailSender::smtp(&config::SmtpMailer {
            enable: true,
            host: "127.0.0.1".to_string(),
            port: server.local_addr().expect("its address").port(),
            secure: None,
            tls: Some(config::MailerTls::None),
            auth: None,
            hello_name: None,
        })
        .expect("a sender");
        let sending = tokio::spawn(async move {
            sender
                .mail(&Email {
                    from: Some("a@example.com".to_string()),
                    to: "b@example.com".to_string(),
                    subject: "Hi".to_string(),
                    text: "Hi".to_string(),
                    ..Default::default()
                })
                .await
        });
        // Connected, and then silence.
        let _connection = server.accept().await.expect("the sender connects");
        tokio::time::pause();

        let sent = tokio::time::timeout(std::time::Duration::from_secs(3600), sending)
            .await
            .expect("the sender gives up")
            .expect("no panic");
        let error = sent.expect_err("the mail was not taken").to_string();
        assert!(error.contains("within 60 seconds"), "{error}");
    }

    #[tokio::test]
    async fn can_send_email() {
        let stub = StubTransport::new_ok();

        let sender = EmailSender {
            transport: EmailTransport::Test(stub.clone()),
        };

        let html = r"
;<html>
    <body>
        Test Message
    </body>
</html>";

        let data = Email {
            from: Some("test@framework.com".to_string()),
            to: "user1@framework.com".to_string(),
            reply_to: None,
            subject: "Email Subject".to_string(),
            text: "Welcome".to_string(),
            html: html.to_string(),
            bcc: None,
            cc: None,
            headers: None,
        };
        assert!(sender.mail(&data).await.is_ok());

        with_settings!({filters => vec![
            (BOUNDARY, "${1}IDENTIFIER"),
            (r"\w+, \d{1,2} \w+ \d{4} \d{2}:\d{2}:\d{2} [+-]\d{4}", "DATE")
        ]}, {
            assert_debug_snapshot!(stub.messages());
        });
    }

    #[tokio::test]
    async fn can_send_email_with_custom_headers() {
        let stub = StubTransport::new_ok();

        let sender = EmailSender {
            transport: EmailTransport::Test(stub.clone()),
        };

        let html = r"
<html>
    <body>
        Test Message with Headers
    </body>
</html>";

        let headers = crate::mailer::EmailHeaders {
            references: Some("<notification-item-123@example.com>".to_string()),
            in_reply_to: Some("<notification-item-123@example.com>".to_string()),
            message_id: Some("<notification-item-123-1234567890@example.com>".to_string()),
        };

        let data = Email {
            from: Some("test@framework.com".to_string()),
            to: "user1@framework.com".to_string(),
            reply_to: None,
            subject: "Email Subject with Headers".to_string(),
            text: "Welcome with headers".to_string(),
            html: html.to_string(),
            bcc: None,
            cc: None,
            headers: Some(headers),
        };
        assert!(sender.mail(&data).await.is_ok());

        with_settings!({filters => vec![
            (BOUNDARY, "${1}IDENTIFIER"),
            (r"\w+, \d{1,2} \w+ \d{4} \d{2}:\d{2}:\d{2} [+-]\d{4}", "DATE")
        ]}, {
            assert_debug_snapshot!(stub.messages());
        });
    }

    #[tokio::test]
    async fn can_send_multi_email_with_multiple_to_recipients() {
        let stub = StubTransport::new_ok();
        let sender = EmailSender {
            transport: EmailTransport::Test(stub.clone()),
        };
        let data = MultiEmail {
            from: Some("test@framework.com".to_string()),
            to: vec![
                "user1@framework.com".to_string(),
                "user2@framework.com".to_string(),
            ],
            subject: "Multi-To".to_string(),
            text: "Hello".to_string(),
            html: "<html><body>Hello</body></html>".to_string(),
            ..Default::default()
        };
        assert!(sender.mail_multi(&data).await.is_ok());
        with_settings!({filters => vec![
            (BOUNDARY, "${1}IDENTIFIER"),
            (r"\w+, \d{1,2} \w+ \d{4} \d{2}:\d{2}:\d{2} [+-]\d{4}", "DATE")
        ]}, {
            assert_debug_snapshot!(stub.messages());
        });
    }

    #[tokio::test]
    async fn can_send_multi_email_with_multiple_bcc_recipients() {
        let stub = StubTransport::new_ok();
        let sender = EmailSender {
            transport: EmailTransport::Test(stub.clone()),
        };
        let data = MultiEmail {
            from: Some("test@framework.com".to_string()),
            to: vec!["user1@framework.com".to_string()],
            bcc: vec![
                "bcc1@framework.com".to_string(),
                "bcc2@framework.com".to_string(),
            ],
            subject: "Multi-BCC".to_string(),
            text: "Hello".to_string(),
            html: "<html><body>Hello</body></html>".to_string(),
            ..Default::default()
        };
        assert!(sender.mail_multi(&data).await.is_ok());
        with_settings!({filters => vec![
            (BOUNDARY, "${1}IDENTIFIER"),
            (r"\w+, \d{1,2} \w+ \d{4} \d{2}:\d{2}:\d{2} [+-]\d{4}", "DATE")
        ]}, {
            assert_debug_snapshot!(stub.messages());
        });
    }

    #[tokio::test]
    async fn can_send_multi_email_with_multiple_cc_recipients() {
        let stub = StubTransport::new_ok();
        let sender = EmailSender {
            transport: EmailTransport::Test(stub.clone()),
        };
        let data = MultiEmail {
            from: Some("test@framework.com".to_string()),
            to: vec!["user1@framework.com".to_string()],
            cc: vec![
                "cc1@framework.com".to_string(),
                "cc2@framework.com".to_string(),
            ],
            subject: "Multi-CC".to_string(),
            text: "Hello".to_string(),
            html: "<html><body>Hello</body></html>".to_string(),
            ..Default::default()
        };
        assert!(sender.mail_multi(&data).await.is_ok());
        with_settings!({filters => vec![
            (BOUNDARY, "${1}IDENTIFIER"),
            (r"\w+, \d{1,2} \w+ \d{4} \d{2}:\d{2}:\d{2} [+-]\d{4}", "DATE")
        ]}, {
            assert_debug_snapshot!(stub.messages());
        });
    }
}
