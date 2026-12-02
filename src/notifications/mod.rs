//! Notifications: define a notifier once, deliver it to Slack, a webhook and
//! email in the background.
//!
//! A notifier is any `Serialize` struct that implements [`Notifier`]: it
//! says what the notification reads like ([`Notifier::message`]) and where it
//! goes ([`Notifier::channels`]). [`Notifier::deliver_later`] renders one
//! [`Delivery`] per channel and hands each to the built-in
//! [`NotificationWorker`] on the `notifications` queue, so a slow or broken
//! channel never blocks or fails the request that triggered it, and each
//! channel is retried on its own (a Slack outage does not re-send the email).
//!
//! ```rust,ignore
//! use loco_rs::prelude::*;
//! use loco_rs::notifications::{Channel, Message, Notifier};
//!
//! #[derive(Serialize)]
//! pub struct QueuePaused {
//!     pub by: String,
//!     pub reason: String,
//! }
//!
//! impl Notifier for QueuePaused {
//!     fn message(&self) -> Message {
//!         Message::new(format!("Queue paused by {}", self.by)).body(&self.reason)
//!     }
//!
//!     fn channels(&self, _ctx: &AppContext) -> Vec<Channel> {
//!         vec![Channel::slack(), Channel::webhook()]
//!     }
//! }
//!
//! QueuePaused { by: "ana".into(), reason: "deploy freeze".into() }
//!     .deliver_later(&ctx)
//!     .await;
//! ```

mod channel;
pub mod destination;
#[cfg(feature = "mailer")]
pub mod email;
pub mod slack;
pub mod testing;
pub mod webhook;

use std::{collections::BTreeMap, fmt, sync::Mutex, time::Duration};

use async_trait::async_trait;
pub use channel::Channel;
pub use destination::{set_destinations, Destination, Destinations};
#[cfg(feature = "mailer")]
pub use email::EmailContent;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::{
    app::AppContext,
    bgworker::{BackgroundWorker, Queue, RetryPolicy},
    config::{Notifications, WorkerMode},
    Error, Result,
};

/// The queue notification deliveries are enqueued on.
pub const QUEUE: &str = "notifications";

/// One `name: value` line of a [`Message`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Field {
    pub name: String,
    pub value: String,
}

/// What a notification says, independent of channel. Each channel renders
/// it its own way; override the `*_payload` / `email` methods on
/// [`Notifier`] for full control.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Message {
    pub title: String,
    pub body: Option<String>,
    pub url: Option<String>,
    pub fields: Vec<Field>,
}

impl Message {
    #[must_use]
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            ..Self::default()
        }
    }

    #[must_use]
    pub fn body(mut self, body: impl Into<String>) -> Self {
        self.body = Some(body.into());
        self
    }

    #[must_use]
    pub fn url(mut self, url: impl Into<String>) -> Self {
        self.url = Some(url.into());
        self
    }

    #[must_use]
    pub fn field(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.fields.push(Field {
            name: name.into(),
            value: value.into(),
        });
        self
    }
}

/// What a single [`Notifier::deliver_later`] call did, per channel.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Report {
    /// Handed to the queue (or, in `ForegroundBlocking` mode, sent).
    pub accepted: usize,
    /// Not configured: a default channel with no config, or an empty URL.
    /// Also a [`Channel::slack_for`] or [`Channel::webhook_for`] key that the
    /// app's [`Destinations`] does not know, when the delivery runs inline
    /// (`deliver_now`, `ForegroundBlocking` mode, or while recording). A
    /// queued delivery only finds that out when the job runs; the worker then
    /// logs and drops it.
    pub skipped: usize,
    /// Could not be rendered or enqueued (or, in `ForegroundBlocking` mode,
    /// failed to send). Logged; never returned as an error. Also a Slack or
    /// webhook delivery refused by `notifications.outbound` when it runs
    /// inline; a queued one is logged and dropped by the worker, not retried.
    pub failed: usize,
}

/// A notification type. Implement it on a `Serialize` struct holding the
/// event's data; that data is also sent as `data` in webhook payloads.
#[async_trait]
#[diagnostic::on_unimplemented(
    message = "`{Self}` does not implement `Notifier`",
    label = "this type must implement `Notifier`",
    note = "implement `Notifier` on a `Serialize` struct holding the event data (`cargo loco generate notifier <name>`)",
)]
pub trait Notifier: Serialize + Send + Sync + Sized {
    /// The event name sent to webhooks (`X-Loco-Event`). Defaults to the
    /// type name in `snake_case`, e.g. `QueuePaused` → `queue_paused`.
    #[must_use]
    fn event() -> String {
        use heck::ToSnakeCase;
        let name = std::any::type_name::<Self>();
        name.rsplit("::").next().unwrap_or(name).to_snake_case()
    }

    /// The notification's content.
    fn message(&self) -> Message;

    /// Where to deliver it. Decided per notification, so it can depend on
    /// the data (a per-project Slack URL) or on `ctx` (an environment).
    fn channels(&self, ctx: &AppContext) -> Vec<Channel>;

    /// Background-queue priority for the deliveries.
    #[must_use]
    fn priority() -> Option<i32> {
        None
    }

    /// The JSON sent to a Slack incoming webhook. Defaults to
    /// [`slack::payload`].
    fn slack_payload(&self, message: &Message) -> Value {
        slack::payload(message)
    }

    /// The JSON body of a webhook. Receives the default payload (`id`,
    /// `event`, `created_at`, `title`, `body`, `url`, `fields`, and `data`
    /// holding this notifier serialized) and returns what is sent.
    fn webhook_payload(&self, payload: Value) -> Value {
        payload
    }

    /// The email's parts. Defaults to [`EmailContent::from_message`]; use
    /// [`EmailContent::from_template`] to render mailer templates.
    ///
    /// # Errors
    /// When rendering fails; that channel is then reported as failed.
    #[cfg(feature = "mailer")]
    fn email(&self, message: &Message) -> Result<EmailContent> {
        Ok(EmailContent::from_message(message))
    }

    /// Renders one [`Delivery`] per deliverable channel.
    ///
    /// # Errors
    /// When the notifier cannot be serialized or a channel fails to render.
    fn deliveries(&self, ctx: &AppContext) -> Result<(Vec<Delivery>, usize)> {
        let message = self.message();
        let event = Self::event();
        let mut deliveries = Vec::new();
        let mut skipped = 0;
        for channel in self.channels(ctx) {
            if !channel.is_deliverable(ctx) {
                tracing::warn!(
                    event,
                    channel = channel.name(),
                    "notification channel not configured; skipping"
                );
                skipped += 1;
                continue;
            }
            let id = uuid::Uuid::new_v4().to_string();
            let target = match channel {
                Channel::Slack { webhook_url } => Target::Slack {
                    webhook_url,
                    payload: self.slack_payload(&message),
                },
                Channel::SlackFor { key } => Target::SlackFor {
                    key,
                    payload: self.slack_payload(&message),
                },
                Channel::Webhook {
                    url,
                    secret,
                    headers,
                } => Target::Webhook {
                    url,
                    secret,
                    headers,
                    payload: self.webhook_payload(webhook_envelope(self, &id, &event, &message)?),
                },
                Channel::WebhookFor { key, headers } => Target::WebhookFor {
                    key,
                    headers,
                    payload: self.webhook_payload(webhook_envelope(self, &id, &event, &message)?),
                },
                #[cfg(feature = "mailer")]
                Channel::Email { to, from } => Target::Email {
                    to,
                    from,
                    content: self.email(&message)?,
                },
            };
            deliveries.push(Delivery {
                id,
                event: event.clone(),
                target,
            });
        }
        Ok((deliveries, skipped))
    }

    /// Delivers to every channel in the background, through the
    /// `notifications` queue. Never fails: problems are logged and counted
    /// in the returned [`Report`], so calling this cannot break a request.
    async fn deliver_later(&self, ctx: &AppContext) -> Report {
        let event = Self::event();
        let (deliveries, skipped) = match self.deliveries(ctx) {
            Ok(rendered) => rendered,
            Err(err) => {
                tracing::error!(
                    event,
                    err = err.to_string(),
                    "could not render notification"
                );
                return Report {
                    failed: 1,
                    ..Report::default()
                };
            }
        };
        let mut report = Report {
            skipped,
            ..Report::default()
        };
        // In `ForegroundBlocking` mode, send here as `perform_later` would,
        // but keep the outcome, so a destination that is gone is not counted
        // as sent.
        let inline = (testing::is_recording(ctx)
            || matches!(ctx.config.workers.mode, WorkerMode::ForegroundBlocking))
        .then(|| Inline::new(ctx));
        if let Some(inline) = inline {
            for delivery in deliveries {
                let channel = delivery.target.name();
                match inline.deliver(ctx, delivery).await {
                    Ok(outcome) => report.count(outcome),
                    Err(err) => {
                        tracing::error!(
                            event,
                            channel,
                            err = err.to_string(),
                            "notification delivery failed"
                        );
                        report.failed += 1;
                    }
                }
            }
            return report;
        }
        for delivery in deliveries {
            let channel = delivery.target.name();
            match NotificationWorker::perform_later_with_priority(ctx, delivery, Self::priority())
                .await
            {
                Ok(_) => report.accepted += 1,
                Err(err) => {
                    tracing::error!(
                        event,
                        channel,
                        err = err.to_string(),
                        "notification delivery failed"
                    );
                    report.failed += 1;
                }
            }
        }
        report
    }

    /// Delivers to every channel now, in this task, bypassing the queue and
    /// its retries. For tasks, scripts and tests.
    ///
    /// # Errors
    /// After trying every channel, when any of them failed.
    async fn deliver_now(&self, ctx: &AppContext) -> Result<Report> {
        let (deliveries, skipped) = self.deliveries(ctx)?;
        let inline = Inline::new(ctx);
        let mut report = Report {
            skipped,
            ..Report::default()
        };
        let mut errors = Vec::new();
        for delivery in deliveries {
            let channel = delivery.target.name();
            match inline.deliver(ctx, delivery).await {
                Ok(Outcome::Refused) => {
                    report.count(Outcome::Refused);
                    errors.push(format!("{channel}: refused by notifications.outbound"));
                }
                Ok(outcome) => report.count(outcome),
                Err(err) => {
                    report.failed += 1;
                    errors.push(format!("{channel}: {err}"));
                }
            }
        }
        if errors.is_empty() {
            Ok(report)
        } else {
            Err(Error::Message(format!(
                "notification delivery failed: {}",
                errors.join("; ")
            )))
        }
    }
}

impl Report {
    const fn count(&mut self, outcome: Outcome) {
        match outcome {
            Outcome::Delivered => self.accepted += 1,
            Outcome::Gone => self.skipped += 1,
            Outcome::Refused => self.failed += 1,
        }
    }
}

/// What became of one delivery that was sent (or recorded) without an error.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Outcome {
    /// Sent, recorded, or permanently rejected by the receiver (logged).
    Delivered,
    /// The keyed destination no longer exists; logged and dropped.
    Gone,
    /// The URL is invalid or its address is refused by
    /// `notifications.outbound`; logged and dropped, never retried.
    Refused,
}

/// Delivers in this task instead of through the queue.
enum Inline {
    Record(testing::Recorder),
    Send(Box<NotificationWorker>),
}

impl Inline {
    /// Records when recording is on, else sends.
    fn new(ctx: &AppContext) -> Self {
        testing::recorder(ctx).map_or_else(
            || Self::Send(Box::new(NotificationWorker::build(ctx))),
            Self::Record,
        )
    }

    async fn deliver(&self, ctx: &AppContext, delivery: Delivery) -> Result<Outcome> {
        match self {
            Self::Record(recorder) => recorder.record(ctx, delivery).await,
            Self::Send(worker) => worker.send(delivery).await,
        }
    }
}

/// The default webhook body: `id`, `event`, `created_at`, the message, and
/// the notifier as `data`.
fn webhook_envelope<N: Notifier>(
    notifier: &N,
    id: &str,
    event: &str,
    message: &Message,
) -> Result<Value> {
    Ok(json!({
        "id": id,
        "event": event,
        "created_at": crate::clock::now().to_rfc3339(),
        "title": message.title,
        "body": message.body,
        "url": message.url,
        "fields": message.fields,
        "data": serde_json::to_value(notifier)?,
    }))
}

/// A rendered notification for one channel: the job payload of
/// [`NotificationWorker`].
///
/// Destinations and secrets from config, and those of
/// keyed channels ([`Channel::slack_for`], [`Channel::webhook_for`]), are not
/// in it; they are read when the job runs.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Delivery {
    /// Stable across retries; sent to webhooks as `X-Loco-Delivery`.
    pub id: String,
    pub event: String,
    pub target: Target,
}

/// A rendered destination. `None` destinations are resolved from the
/// `notifications:` config, and `*_for` keys through the app's
/// [`Destinations`], when the job runs.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "channel", rename_all = "snake_case")]
#[non_exhaustive]
pub enum Target {
    Slack {
        webhook_url: Option<String>,
        payload: Value,
    },
    Webhook {
        url: Option<String>,
        secret: Option<String>,
        #[serde(default)]
        headers: BTreeMap<String, String>,
        payload: Value,
    },
    /// A Slack message to the URL [`Destinations`] gives for `key`.
    SlackFor { key: String, payload: Value },
    /// A webhook to the URL, secret and headers [`Destinations`] gives for
    /// `key`; `headers` are the channel's own and win.
    WebhookFor {
        key: String,
        #[serde(default)]
        headers: BTreeMap<String, String>,
        payload: Value,
    },
    #[cfg(feature = "mailer")]
    Email {
        to: Vec<String>,
        from: Option<String>,
        content: EmailContent,
    },
}

// Slack URLs, secrets and header values are credentials: `Debug` hides them.
impl fmt::Debug for Target {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Slack {
                webhook_url,
                payload,
            } => f
                .debug_struct("Slack")
                .field("webhook_url", &webhook_url.as_ref().map(|_| "<redacted>"))
                .field("payload", payload)
                .finish(),
            Self::Webhook {
                url,
                secret,
                headers,
                payload,
            } => f
                .debug_struct("Webhook")
                .field("url", url)
                .field("secret", &secret.as_ref().map(|_| "<redacted>"))
                .field("headers", &headers.keys().collect::<Vec<_>>())
                .field("payload", payload)
                .finish(),
            Self::SlackFor { key, payload } => f
                .debug_struct("SlackFor")
                .field("key", key)
                .field("payload", payload)
                .finish(),
            Self::WebhookFor {
                key,
                headers,
                payload,
            } => f
                .debug_struct("WebhookFor")
                .field("key", key)
                .field("headers", &headers.keys().collect::<Vec<_>>())
                .field("payload", payload)
                .finish(),
            #[cfg(feature = "mailer")]
            Self::Email { to, from, content } => f
                .debug_struct("Email")
                .field("to", to)
                .field("from", from)
                .field("content", content)
                .finish(),
        }
    }
}

impl Target {
    #[must_use]
    pub const fn name(&self) -> &'static str {
        match self {
            Self::Slack { .. } | Self::SlackFor { .. } => "slack",
            Self::Webhook { .. } | Self::WebhookFor { .. } => "webhook",
            #[cfg(feature = "mailer")]
            Self::Email { .. } => "email",
        }
    }
}

/// Sends one [`Delivery`].
///
/// Registered automatically at boot when the `notifications` feature is on;
/// a failed send returns an error so the queue retries it
/// (`notifications.max_retries`, Postgres and `SQLite`). Permanent rejections (4xx other than 408 and 429) and destinations refused by `notifications.outbound` are logged at warn and dropped, not retried.
pub struct NotificationWorker {
    ctx: AppContext,
    http: reqwest::Client,
}

#[async_trait]
impl BackgroundWorker<Delivery> for NotificationWorker {
    fn queue() -> Option<String> {
        Some(QUEUE.to_string())
    }

    fn build(ctx: &AppContext) -> Self {
        Self {
            ctx: ctx.clone(),
            http: http_client(ctx),
        }
    }

    async fn perform(&self, delivery: Delivery) -> Result<()> {
        // A destination that is gone completes the job: retrying cannot help.
        self.send(delivery).await.map(|_| ())
    }
}

impl NotificationWorker {
    /// Resolves and sends one delivery, saying whether it went anywhere.
    async fn send(&self, delivery: Delivery) -> Result<Outcome> {
        let channel = delivery.target.name();
        let config = self.ctx.config.notifications.as_ref();
        match resolve(&self.ctx, delivery.target).await? {
            // A refused address is checked on the resolved URL, so keyed
            // (`_for`) destinations read at run time are guarded too.
            Resolved::Slack { url, payload } => {
                if refused("slack", config, &url) {
                    return Ok(Outcome::Refused);
                }
                slack::send(&self.http, &url, &payload).await
            }
            Resolved::Webhook {
                url,
                secret,
                headers,
                payload,
            } => {
                if refused("webhook", config, &url) {
                    return Ok(Outcome::Refused);
                }
                webhook::send(
                    &self.http,
                    webhook::Request {
                        url: &url,
                        secret: secret.as_deref(),
                        headers: &headers,
                        event: &delivery.event,
                        delivery_id: &delivery.id,
                        payload: &payload,
                    },
                )
                .await
            }
            #[cfg(feature = "mailer")]
            Resolved::Email { to, from, content } => {
                email::send(&self.ctx, to, from, content).await?;
                Ok(Outcome::Delivered)
            }
            Resolved::Gone { key } => {
                warn_gone(&delivery.event, channel, &key);
                Ok(Outcome::Gone)
            }
        }
    }
}

/// Logs a keyed delivery whose destination [`Destinations`] no longer knows.
pub(crate) fn warn_gone(event: &str, channel: &str, key: &str) {
    tracing::warn!(
        event,
        channel,
        key,
        "notification destination no longer exists; dropping delivery"
    );
}

/// A [`Target`] with its destination looked up: what is actually sent.
pub(crate) enum Resolved {
    Slack {
        url: String,
        payload: Value,
    },
    Webhook {
        url: String,
        secret: Option<String>,
        headers: BTreeMap<String, String>,
        payload: Value,
    },
    #[cfg(feature = "mailer")]
    Email {
        to: Vec<String>,
        from: Option<String>,
        content: EmailContent,
    },
    /// A keyed destination that [`Destinations`] no longer knows.
    Gone {
        key: String,
    },
}

/// Reads a target's destination from config or the app's [`Destinations`],
/// now, as the job runs.
pub(crate) async fn resolve(ctx: &AppContext, target: Target) -> Result<Resolved> {
    let config = ctx.config.notifications.as_ref();
    Ok(match target {
        Target::Slack {
            webhook_url,
            payload,
        } => Resolved::Slack {
            url: slack_url(config, webhook_url)?,
            payload,
        },
        Target::Webhook {
            url,
            secret,
            headers,
            payload,
        } => {
            let (url, secret, headers) = webhook_destination(config, url, secret, headers)?;
            Resolved::Webhook {
                url,
                secret,
                headers,
                payload,
            }
        }
        Target::SlackFor { key, payload } => {
            match destination::resolve(ctx, "slack", &key).await? {
                Some(found) => Resolved::Slack {
                    url: found.url,
                    payload,
                },
                None => Resolved::Gone { key },
            }
        }
        Target::WebhookFor {
            key,
            mut headers,
            payload,
        } => match destination::resolve(ctx, "webhook", &key).await? {
            Some(found) => {
                merge_headers(&mut headers, found.headers);
                Resolved::Webhook {
                    url: found.url,
                    secret: found.secret.filter(|s| !s.is_empty()),
                    headers,
                    payload,
                }
            }
            None => Resolved::Gone { key },
        },
        #[cfg(feature = "mailer")]
        Target::Email { to, from, content } => Resolved::Email { to, from, content },
    })
}

/// Adds each of `defaults` to `headers` unless `headers` already has that
/// name in any letter case: HTTP header names are case-insensitive, so
/// `authorization` on the channel must replace `Authorization` from the
/// destination or config, not be sent alongside it.
fn merge_headers(headers: &mut BTreeMap<String, String>, defaults: BTreeMap<String, String>) {
    for (name, value) in defaults {
        if !headers.keys().any(|own| own.eq_ignore_ascii_case(&name)) {
            headers.insert(name, value);
        }
    }
}

/// The context's shared HTTP client, built on first use with
/// `notifications.timeout_secs`.
#[derive(Clone)]
struct HttpClient(reqwest::Client);

/// Serializes the first insert of a context's client.
static HTTP_INIT: Mutex<()> = Mutex::new(());

fn http_client(ctx: &AppContext) -> reqwest::Client {
    if let Some(HttpClient(client)) = ctx.shared_store.get::<HttpClient>() {
        return client;
    }
    let _guard = HTTP_INIT
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some(HttpClient(client)) = ctx.shared_store.get::<HttpClient>() {
        return client;
    }
    let timeout = ctx
        .config
        .notifications
        .as_ref()
        .map_or(10, |n| n.timeout_secs);
    let guard = ctx
        .config
        .notifications
        .as_ref()
        .map(|n| n.outbound.clone())
        .unwrap_or_default();
    // Never fall back to a plain client: it would skip the outbound guard.
    // Building only fails when the TLS backend cannot start, which no
    // client could work around.
    let client = guard
        .apply(reqwest::Client::builder().timeout(Duration::from_secs(timeout)))
        .build()
        .unwrap_or_else(|err| {
            panic!("notifications: could not build the guarded HTTP client: {err}")
        });
    ctx.shared_store.insert(HttpClient(client.clone()));
    client
}

/// Whether an HTTP answer can never succeed on retry: any 4xx except
/// `408 Request Timeout` and `429 Too Many Requests`.
pub(crate) fn is_permanent(status: reqwest::StatusCode) -> bool {
    status.is_client_error()
        && status != reqwest::StatusCode::REQUEST_TIMEOUT
        && status != reqwest::StatusCode::TOO_MANY_REQUESTS
}

/// Turns an HTTP answer into the worker's result: success is `Ok`, a
/// permanent rejection is logged and dropped (retrying cannot help), and
/// anything else is an error so the queue retries.
pub(crate) fn check_status(
    channel: &str,
    status: reqwest::StatusCode,
    detail: impl FnOnce() -> String,
) -> Result<()> {
    if status.is_success() {
        Ok(())
    } else if is_permanent(status) {
        tracing::warn!(channel, %status, "notification rejected; not retrying");
        Ok(())
    } else {
        let detail = detail();
        Err(Error::Message(format!(
            "{channel} answered {status}{}{detail}",
            if detail.is_empty() { "" } else { ": " }
        )))
    }
}

/// The Slack URL of a delivery: its own, else `notifications.slack`.
fn slack_url(config: Option<&Notifications>, webhook_url: Option<String>) -> Result<String> {
    webhook_url
        .or_else(|| {
            config
                .and_then(|c| c.slack.as_ref())
                .map(|s| s.webhook_url.clone())
        })
        .filter(|u| !u.trim().is_empty())
        .ok_or_else(|| {
            Error::string("slack notification: notifications.slack.webhook_url is not set")
        })
}

/// The URL, secret and headers of a webhook delivery. An explicit URL keeps
/// its own secret; the default one takes `notifications.webhook`'s secret and
/// headers.
fn webhook_destination(
    config: Option<&Notifications>,
    url: Option<String>,
    secret: Option<String>,
    mut headers: BTreeMap<String, String>,
) -> Result<(String, Option<String>, BTreeMap<String, String>)> {
    let (url, secret) = if let Some(url) = url {
        (url, secret)
    } else {
        let defaults = config.and_then(|c| c.webhook.as_ref()).ok_or_else(|| {
            Error::string("webhook notification: notifications.webhook is not set")
        })?;
        merge_headers(&mut headers, defaults.headers.clone());
        (
            defaults.url.clone(),
            secret.or_else(|| defaults.secret.clone()),
        )
    };
    if url.trim().is_empty() {
        return Err(Error::string("webhook notification: no URL"));
    }
    let secret = secret.filter(|s| !s.is_empty());
    Ok((url, secret, headers))
}

/// Registers [`NotificationWorker`] with the retry policy from config.
pub(crate) async fn register_worker(ctx: &AppContext, queue: &Queue) -> Result<()> {
    let config = ctx.config.notifications.clone().unwrap_or_default();
    queue
        .register_with_retry_policy(
            NotificationWorker::build(ctx),
            RetryPolicy {
                max_retries: config.max_retries,
                backoff: Duration::from_secs(config.retry_backoff_secs),
            },
        )
        .await
}

/// Whether `url` is refused by `notifications.outbound` before sending
/// (IP-literal hosts; names are checked as they resolve). A refusal cannot
/// succeed on retry, so it is logged at warn and the delivery dropped.
fn refused(channel: &str, config: Option<&Notifications>, url: &str) -> bool {
    let default = crate::net::OutboundGuard::default();
    let guard = config.map_or(&default, |c| &c.outbound);
    match guard.check_url(url) {
        Ok(()) => false,
        Err(crate::net::RefusedUrl::Invalid) => {
            tracing::warn!(channel, "invalid notification URL; not retrying");
            true
        }
        Err(err) => {
            tracing::warn!(channel, error = %err, "notification refused; not retrying");
            true
        }
    }
}

/// Turns a transport error into the worker's result: an address refused by
/// `notifications.outbound` (a name that resolved to it, or a redirect) is
/// logged at warn and dropped as [`Outcome::Refused`], anything else retries.
pub(crate) fn transport_error(channel: &str, err: reqwest::Error) -> Result<Outcome> {
    if crate::net::is_blocked(&err) {
        tracing::warn!(channel, error = %err.without_url(), "notification refused; not retrying");
        Ok(Outcome::Refused)
    } else {
        Err(http_error(channel, err))
    }
}

/// A transport error without its URL: Slack webhook URLs are secrets, and
/// reqwest puts the URL in its error text.
pub(crate) fn http_error(channel: &str, err: reqwest::Error) -> Error {
    Error::Message(format!("{channel} delivery failed: {}", err.without_url()))
}

#[cfg(test)]
mod tests;
