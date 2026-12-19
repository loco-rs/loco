//! Server warnings (Rails `db_warnings_action`, D1987): what to do with the `WARNING` a
//! PostgreSQL statement raises. [`Db::warnings`](crate::Db::warnings) sets the policy.
//!
//! sqlx 0.9.1 hands a server notice to nobody: it only emits it as a `tracing` event on the
//! target `sqlx::postgres::notice` (message and level, no SQLSTATE). The driver wraps each
//! statement future in a per-call capture dispatcher that records those events and forwards
//! every event to the dispatcher that was current, so application logging is unchanged and
//! capture works with or without an installed subscriber. With the default
//! ([`WarningAction::Ignore`]) nothing is wrapped and nothing is captured.

// SQLite has no server notices: a SQLite-only build keeps the policy type but never applies it.
#![cfg_attr(not(feature = "postgres"), allow(dead_code))]

use std::fmt;

pub use crate::error::Warning;
use std::sync::{Arc, Mutex};

/// What happens to a warning (Rails `:ignore`, `:log`, `:raise`, `:report`, or a proc).
#[derive(Clone, Default)]
pub enum WarningAction {
    /// Nothing; the statement is not even watched. The default.
    #[default]
    Ignore,
    /// A `tracing::warn!` on target `loco_orm::warning`.
    Log,
    /// The statement returns [`Error::Warning`](crate::Error::Warning) (a statement that failed
    /// for its own reason keeps that error).
    Raise,
    /// A `tracing::error!` on target `loco_orm::warning`, for an error reporter to pick up.
    Report,
    /// Your own handler, called once per warning.
    Custom(Arc<dyn Fn(&Warning) + Send + Sync>),
}

impl fmt::Debug for WarningAction {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Ignore => "Ignore",
            Self::Log => "Log",
            Self::Raise => "Raise",
            Self::Report => "Report",
            Self::Custom(_) => "Custom",
        })
    }
}

/// An action plus the warnings it leaves alone (Rails `db_warnings_ignore`).
#[derive(Clone, Debug, Default)]
pub struct WarningPolicy {
    action: WarningAction,
    ignore_messages: Vec<String>,
    ignore_codes: Vec<String>,
}

impl WarningPolicy {
    /// A policy that applies `action` to every `WARNING`.
    #[must_use]
    pub fn new(action: WarningAction) -> Self {
        Self {
            action,
            ignore_messages: Vec::new(),
            ignore_codes: Vec::new(),
        }
    }

    /// Leave alone warnings whose message contains `text`.
    #[must_use]
    pub fn ignore_message(mut self, text: impl Into<String>) -> Self {
        self.ignore_messages.push(text.into());
        self
    }

    /// Leave alone warnings with this SQLSTATE (see [`Warning::sqlstate`]).
    #[must_use]
    pub fn ignore_code(mut self, code: impl Into<String>) -> Self {
        self.ignore_codes.push(code.into());
        self
    }

    pub(crate) const fn watching(&self) -> bool {
        !matches!(self.action, WarningAction::Ignore)
    }

    /// Run the action over what a statement raised. `Err` is the first warning to raise.
    pub(crate) fn apply(&self, seen: Vec<Warning>) -> Result<(), Warning> {
        let mut raise = None;
        for w in seen {
            // Notice-level output is informational: no action sees it.
            if w.level != "WARNING"
                || self.ignore_codes.contains(&w.sqlstate)
                || self
                    .ignore_messages
                    .iter()
                    .any(|m| w.message.contains(m.as_str()))
            {
                continue;
            }
            match &self.action {
                WarningAction::Ignore => {}
                WarningAction::Log => {
                    tracing::warn!(target: "loco_orm::warning", "[loco_orm::Warning] {w}");
                }
                WarningAction::Report => {
                    tracing::error!(target: "loco_orm::warning", "[loco_orm::Warning] {w}");
                }
                WarningAction::Custom(f) => f(&w),
                WarningAction::Raise => {
                    raise.get_or_insert(w);
                }
            }
        }
        raise.map_or(Ok(()), Err)
    }
}

impl From<WarningAction> for WarningPolicy {
    fn from(action: WarningAction) -> Self {
        Self::new(action)
    }
}

/// The policy a pool shares.
pub(crate) type Slot = Arc<Mutex<WarningPolicy>>;

pub(crate) fn current(slot: &Slot) -> WarningPolicy {
    slot.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clone()
}

#[cfg(feature = "postgres")]
pub(crate) use capture::watch;

#[cfg(feature = "postgres")]
mod capture {
    use super::{Slot, Warning};
    use crate::error::{Error, Result};
    use std::sync::{Arc, Mutex};
    use tracing::instrument::WithSubscriber;
    use tracing::subscriber::Interest;
    use tracing::{span, Dispatch, Event, Metadata, Subscriber};

    const TARGET: &str = "sqlx::postgres::notice";

    /// Records the notice events of one statement and passes every event on to `inner`.
    struct Capture {
        inner: Dispatch,
        seen: Arc<Mutex<Vec<(tracing::Level, String)>>>,
    }

    struct Message(String);
    impl tracing::field::Visit for Message {
        fn record_debug(&mut self, field: &tracing::field::Field, value: &dyn std::fmt::Debug) {
            if field.name() == "message" {
                self.0 = format!("{value:?}");
            }
        }
        fn record_str(&mut self, field: &tracing::field::Field, value: &str) {
            if field.name() == "message" {
                value.clone_into(&mut self.0);
            }
        }
    }

    impl Subscriber for Capture {
        fn register_callsite(&self, _: &'static Metadata<'static>) -> Interest {
            Interest::sometimes()
        }
        fn enabled(&self, meta: &Metadata<'_>) -> bool {
            meta.target() == TARGET || self.inner.enabled(meta)
        }
        fn new_span(&self, attrs: &span::Attributes<'_>) -> span::Id {
            self.inner.new_span(attrs)
        }
        fn record(&self, id: &span::Id, values: &span::Record<'_>) {
            self.inner.record(id, values);
        }
        fn record_follows_from(&self, id: &span::Id, follows: &span::Id) {
            self.inner.record_follows_from(id, follows);
        }
        fn event(&self, event: &Event<'_>) {
            if event.metadata().target() == TARGET {
                let mut message = Message(String::new());
                event.record(&mut message);
                self.seen
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .push((*event.metadata().level(), message.0));
            }
            if self.inner.enabled(event.metadata()) {
                self.inner.event(event);
            }
        }
        fn enter(&self, id: &span::Id) {
            self.inner.enter(id);
        }
        fn exit(&self, id: &span::Id) {
            self.inner.exit(id);
        }
        fn clone_span(&self, id: &span::Id) -> span::Id {
            self.inner.clone_span(id)
        }
        fn try_close(&self, id: span::Id) -> bool {
            self.inner.try_close(id)
        }
    }

    fn level_name(level: tracing::Level) -> &'static str {
        match level {
            tracing::Level::ERROR => "ERROR",
            tracing::Level::WARN => "WARNING",
            tracing::Level::INFO => "NOTICE",
            tracing::Level::DEBUG => "DEBUG",
            _ => "INFO",
        }
    }

    /// Run `work` and apply the pool's warning policy to what the server said meanwhile. The
    /// statement's own error always wins over a warning that would raise.
    pub(crate) async fn watch<T, F: std::future::Future<Output = Result<T>> + ?Sized>(
        slot: &Slot,
        sql: &str,
        work: std::pin::Pin<&mut F>,
    ) -> Result<T> {
        let policy = super::current(slot);
        if !policy.watching() {
            return work.await;
        }
        let seen = Arc::new(Mutex::new(Vec::new()));
        let inner = tracing::dispatcher::get_default(Dispatch::clone);
        let dispatch = Dispatch::new(Capture {
            inner,
            seen: Arc::clone(&seen),
        });
        let out = work.with_subscriber(dispatch).await;
        let warnings: Vec<Warning> = std::mem::take(
            &mut *seen
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner),
        )
        .into_iter()
        .map(|(level, message)| {
            let level = level_name(level);
            Warning {
                sqlstate: if level == "WARNING" { "01000" } else { "00000" }.to_owned(),
                level: level.to_owned(),
                message,
                sql: sql.to_owned(),
            }
        })
        .collect();
        let verdict = policy.apply(warnings);
        match (out, verdict) {
            (Ok(value), Err(warning)) => {
                drop(value);
                Err(Error::Warning(Box::new(warning)))
            }
            (out, _) => out,
        }
    }
}

static SEEN_OIDS: std::sync::Mutex<Vec<u32>> = std::sync::Mutex::new(Vec::new());

/// `true` the first time `oid` is seen (until [`forget_unknown_oids`]).
#[cfg_attr(not(feature = "postgres"), allow(dead_code))]
pub(crate) fn first_sight_of_oid(oid: u32) -> bool {
    let mut seen = SEEN_OIDS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if seen.contains(&oid) {
        false
    } else {
        seen.push(oid);
        true
    }
}

static RELOADED_TYPES: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

/// `true` the first time a result column of the unrecognized type `name` is seen (until [`forget_unknown_oids`]): Rails reloads its
/// type map once for each type it does not know.
pub(crate) fn first_reload_of_type(name: &str) -> bool {
    let mut seen = RELOADED_TYPES
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if seen.iter().any(|n| n == name) {
        false
    } else {
        seen.push(name.to_owned());
        true
    }
}

/// Warn about every unknown OID again (Rails `reset_pool`: a new adapter has a new type map).
pub fn forget_unknown_oids() {
    RELOADED_TYPES
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clear();
    SEEN_OIDS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clear();
}
