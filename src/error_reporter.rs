//! Where errors are reported, as Rails' `Rails.error`.
//!
//! ```rust,ignore (needs an app)
//! if let Err(err) = charge(&post).await {
//!     ctx.errors.report(&err, context!(post_id = post.id));
//! }
//! ```
//!
//! A report goes to every [`ErrorSink`] named in `errors.sinks` (`[log]` when
//! unset). A plugin such as Sentry adds its sink at boot with
//! [`ErrorReporter::register`] and is switched on by naming it:
//!
//! ```yaml
//! errors:
//!   sinks: [log, sentry]
//! ```
//!
//! A server error a request answers with is reported by itself, unless the
//! request already reported one. So is a statement that had no database in
//! scope and whose error nobody looked at (a dropped `tokio::spawn`).

use std::{
    fmt,
    sync::{Arc, RwLock},
};

use serde::Serialize;
use serde_json::{Map, Value};

use crate::instrumentation;

/// The extra facts of one report; build it with [`context!`](crate::context).
pub type Context = Map<String, Value>;

/// `value` as a context entry.
#[doc(hidden)]
pub fn __value<T: Serialize + ?Sized>(value: &T) -> Value {
    serde_json::to_value(value).unwrap_or(Value::Null)
}

/// The context of an error report: `context!(post_id = post.id, plan = "pro")`.
#[macro_export]
macro_rules! context {
    ($($name:ident = $value:expr),* $(,)?) => {{
        #[allow(unused_mut)]
        let mut context = $crate::error_reporter::Context::new();
        $(context.insert(
            stringify!($name).to_string(),
            $crate::error_reporter::__value(&$value),
        );)*
        context
    }};
}

/// One reported error.
#[derive(Debug, Clone)]
pub struct ErrorReport {
    /// The error's `Display`.
    pub message: String,
    /// The error's `Debug`; empty for a report the framework made itself.
    pub details: String,
    /// The app's facts, with the request's id and route when made in one.
    pub context: Context,
    /// Whether the app rescued the error and went on. `false` for one that
    /// reached the client as a server error.
    pub handled: bool,
}

/// A destination for error reports.
pub trait ErrorSink: Send + Sync + 'static {
    /// The name `errors.sinks` switches this sink on by.
    fn name(&self) -> &'static str;

    /// Take one report. It runs on the caller's task, so a sink that sends it
    /// over the network queues it rather than waiting.
    fn report(&self, report: &ErrorReport);
}

/// The built-in `log` sink.
struct LogSink;

impl ErrorSink for LogSink {
    fn name(&self) -> &'static str {
        "log"
    }

    fn report(&self, report: &ErrorReport) {
        // An unhandled error is already in the log with its request.
        if report.handled {
            tracing::error!(
                error.msg = %report.message,
                error.details = %report.details,
                context = %serde_json::to_string(&report.context).unwrap_or_default(),
                "error_report"
            );
        }
    }
}

type Sinks = Arc<[Arc<dyn ErrorSink>]>;

/// `ctx.errors`: clones share their sinks.
#[derive(Clone)]
pub struct ErrorReporter {
    enabled: Arc<[String]>,
    /// Those `enabled` names. A report takes the list and runs without the lock.
    sinks: Arc<RwLock<Sinks>>,
}

impl Default for ErrorReporter {
    fn default() -> Self {
        Self::new(vec!["log".to_string()])
    }
}

impl fmt::Debug for ErrorReporter {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ErrorReporter")
            .field("enabled", &self.enabled)
            .finish_non_exhaustive()
    }
}

impl ErrorReporter {
    /// A reporter sending to the sinks named in `enabled`; `log` is built in.
    #[must_use]
    pub fn new(enabled: Vec<String>) -> Self {
        let reporter = Self {
            enabled: enabled.into(),
            sinks: Arc::new(RwLock::new(Arc::new([]))),
        };
        reporter.register(LogSink);
        reporter
    }

    /// Add a sink. It receives reports when `errors.sinks` names it.
    pub fn register(&self, sink: impl ErrorSink) {
        if !self.enabled.iter().any(|name| name == sink.name()) {
            return;
        }
        let mut sinks = self
            .sinks
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let sink: Arc<dyn ErrorSink> = Arc::new(sink);
        *sinks = sinks.iter().cloned().chain([sink]).collect();
    }

    /// Report an error the app rescued.
    pub fn report<E: fmt::Display + fmt::Debug + ?Sized>(&self, error: &E, context: Context) {
        let mut all = instrumentation::request_context().unwrap_or_default();
        all.extend(context);
        instrumentation::mark_reported();
        self.send(&ErrorReport {
            message: instrumentation::scrub::text(&error.to_string()),
            details: instrumentation::scrub::text(&format!("{error:?}")),
            context: instrumentation::filtered_context(all),
            handled: true,
        });
    }

    pub(crate) fn report_unhandled(&self, message: &str, context: Context) {
        self.send(&ErrorReport {
            message: instrumentation::scrub::text(message),
            details: String::new(),
            context,
            handled: false,
        });
    }

    /// Report the statements that had no database to run on and whose result
    /// was dropped, as in a fire-and-forget `tokio::spawn`: nobody else will.
    /// Such a task belongs to no app, so the app that booted last takes them.
    #[cfg(loco_db)]
    pub(crate) fn take_unseen_scope_errors(&self) {
        let errors = self.clone();
        loco_orm::error::on_unseen_scope_error(
            &["loco_rs::", "axum::", "tower::"],
            move |message, place| {
                // Logged here: the `log` sink leaves an unhandled error to its
                // request, and there is none.
                tracing::error!(
                    error.msg = %instrumentation::scrub::text(message),
                    place = place.unwrap_or("unknown"),
                    "a statement did not run, and its error was dropped"
                );
                let mut context = instrumentation::request_context().unwrap_or_default();
                if let Some(place) = place {
                    context.insert("place".to_string(), Value::String(place.to_string()));
                }
                errors.report_unhandled(message, instrumentation::filtered_context(context));
            },
        );
    }

    fn send(&self, report: &ErrorReport) {
        let sinks = self
            .sinks
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone();
        for sink in &*sinks {
            sink.report(report);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

    use super::*;

    struct Counting(&'static str, Arc<AtomicUsize>);

    impl ErrorSink for Counting {
        fn name(&self) -> &'static str {
            self.0
        }

        fn report(&self, _: &ErrorReport) {
            self.1.fetch_add(1, Relaxed);
        }
    }

    #[test]
    fn a_report_reaches_the_sinks_named_without_copying_the_list() {
        let reporter = ErrorReporter::new(vec!["sentry".to_string()]);
        let (named, other) = (Arc::default(), Arc::default());
        reporter.register(Counting("other", Arc::clone(&other)));
        // A clone made before a sink is added has it too.
        let clone = reporter.clone();
        reporter.register(Counting("sentry", Arc::clone(&named)));

        let report = ErrorReport {
            message: String::new(),
            details: String::new(),
            context: Context::new(),
            handled: true,
        };
        let sent = allocation_counter::measure(|| clone.send(&report));
        assert_eq!((named.load(Relaxed), other.load(Relaxed)), (1, 0));
        assert_eq!(sent.count_total, 0);
    }
}
