//! One run of a job: what the log, the error reports and the jobs it queues say
//! of it.

use std::{future::Future, sync::Arc};

use crate::{
    context,
    error_reporter::ErrorReporter,
    instrumentation::{self, scrub},
    Error,
};

tokio::task_local! {
    /// The request that queued the running job, if one did.
    static QUEUED_BY: Option<Arc<str>>;
}

/// Runs a job's future as work of the request `request_id`.
///
/// Like the other scopes around a job, not an `async fn`: that one holds the
/// future twice, as its argument and as what it awaits.
pub fn queued_by<F: Future>(
    request_id: Option<Arc<str>>,
    job: F,
) -> impl Future<Output = F::Output> {
    QUEUED_BY.scope(request_id, job)
}

/// The id of the request this code runs for: the one being served, or the one
/// that queued the running job.
pub fn request_id() -> Option<Arc<str>> {
    QUEUED_BY
        .try_with(Clone::clone)
        .unwrap_or_else(|_| instrumentation::served_request_id().map(Into::into))
}

/// One run of a job.
#[derive(Clone, Copy)]
pub struct Execution<'a> {
    pub name: &'a str,
    pub id: &'a str,
    /// 1 for the first run.
    pub attempt: u32,
    pub request_id: Option<&'a str>,
}

impl Execution<'_> {
    /// Logs a run that returned an error or panicked, and reports it (Rails'
    /// "Error performing ..." and the executor's `Rails.error.report`).
    pub fn failed(&self, errors: Option<&ErrorReporter>, err: &Error) {
        let Self {
            name,
            id,
            attempt,
            request_id,
        } = *self;
        let error = scrub::text(&err.to_string());
        tracing::error!(
            job = name,
            job_id = id,
            attempt,
            request_id,
            error,
            "Job failed"
        );
        let Some(errors) = errors else {
            return;
        };
        // A job that runs in place is part of its request, which then has
        // nothing more to report.
        let mut context = instrumentation::request_context().unwrap_or_default();
        context.extend(context!(job = name, job_id = id, attempt = attempt));
        if let Some(request_id) = request_id {
            context.extend(context!(request_id = request_id));
        }
        instrumentation::mark_reported();
        errors.report_unhandled(&error, instrumentation::filtered_context(context));
    }
}

#[cfg(test)]
pub(super) mod tests {
    use std::sync::Mutex;

    use super::*;
    use crate::{
        app::AppContext,
        config::WorkerMode,
        error_reporter::{ErrorReport, ErrorSink},
        jobs::{Job, Json},
        Result,
    };

    /// The log at the default level, and the error reports.
    #[derive(Clone, Default)]
    pub struct Seen {
        log: Arc<Mutex<Vec<u8>>>,
        reports: Arc<Mutex<Vec<ErrorReport>>>,
    }

    impl std::io::Write for Seen {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            self.log.lock().expect("the log").extend_from_slice(bytes);
            Ok(bytes.len())
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    impl ErrorSink for Seen {
        fn name(&self) -> &'static str {
            "seen"
        }

        fn report(&self, report: &ErrorReport) {
            self.reports
                .lock()
                .expect("the reports")
                .push(report.clone());
        }
    }

    impl Seen {
        /// Captures what this thread logs until the guard is dropped, and what
        /// `ctx` reports.
        pub fn by(ctx: &mut AppContext) -> (Self, tracing::subscriber::DefaultGuard) {
            let seen = Self::default();
            ctx.errors = ErrorReporter::new(vec!["seen".to_string()]);
            ctx.errors.register(seen.clone());
            let writer = seen.clone();
            let subscriber = tracing_subscriber::fmt()
                .json()
                .with_max_level(tracing::Level::INFO)
                .with_writer(move || writer.clone())
                .finish();
            (seen, tracing::subscriber::set_default(subscriber))
        }

        /// Every line of the log.
        pub fn lines(&self) -> Vec<serde_json::Value> {
            let log = self.log.lock().expect("the log").clone();
            String::from_utf8(log)
                .expect("text")
                .lines()
                .map(|line| serde_json::from_str(line).expect("a JSON line"))
                .collect()
        }

        pub fn errors(&self) -> Vec<serde_json::Value> {
            let mut lines = self.lines();
            lines.retain(|line| line["level"] == "ERROR");
            lines
        }

        pub fn reports(&self) -> Vec<ErrorReport> {
            self.reports.lock().expect("the reports").clone()
        }

        /// One error line and one report say that `job` failed with `error`.
        pub fn assert_failed_once(&self, job: &str, id: &str, attempt: u32, error: &str) {
            let of_run = |fields: &serde_json::Value| {
                fields["job_id"] == *id && fields["attempt"] == attempt
            };
            let mut lines = self.errors();
            lines.retain(|line| of_run(&line["fields"]));
            assert_eq!(lines.len(), 1, "{id} attempt {attempt}: {lines:?}");
            let line = &lines[0]["fields"];
            assert_eq!(line["message"], "Job failed");
            assert_eq!(line["job"], job);
            assert_eq!(line["request_id"], "4f1c");
            assert!(line["error"].as_str().unwrap().contains(error), "{line}");

            let mut reports = self.reports();
            reports.retain(|report| of_run(&report.context.clone().into()));
            assert_eq!(reports.len(), 1, "{id} attempt {attempt}: {reports:?}");
            let report = &reports[0];
            assert!(!report.handled);
            assert!(report.message.contains(error), "{report:?}");
            assert_eq!(report.context["job"], job);
            assert_eq!(report.context["request_id"], "4f1c");
        }
    }

    /// Fails as its argument says.
    pub struct FailingJob;

    impl Job for FailingJob {
        type Args = Json<String>;

        async fn perform(_ctx: &AppContext, how: Json<String>) -> Result<()> {
            assert_ne!(how.0, "panic", "out of paper");
            Err(Error::string("no ink"))
        }
    }

    pub const FAILURES: [(&str, &str); 2] = [("err", "no ink"), ("panic", "out of paper")];

    /// Queues a [`FailingJob`] while the request 4f1c is served.
    pub async fn fail_later(ctx: &AppContext, how: &str) -> Result<String> {
        let how = Json(how.to_string());
        let request_id = Some("4f1c".into());
        // The request id is read when the call is made, not when it is awaited.
        let call = async { FailingJob::perform_later(ctx, &how).await };
        queued_by(request_id, call).await
    }

    #[tokio::test]
    async fn a_job_that_fails_in_the_background_is_logged_and_reported_once() {
        for (how, error) in FAILURES {
            let mut ctx = crate::tests_cfg::app::get_app_context().await;
            ctx.config.workers.mode = WorkerMode::BackgroundAsync;
            let (seen, _guard) = Seen::by(&mut ctx);
            let id = fail_later(&ctx, how).await.unwrap();
            for _ in 0..500 {
                if !seen.reports().is_empty() {
                    break;
                }
                tokio::time::sleep(std::time::Duration::from_millis(10)).await;
            }
            assert_eq!(seen.errors().len(), 1, "{:?}", seen.errors());
            seen.assert_failed_once("FailingJob", &id, 1, error);
        }
    }

    #[tokio::test]
    async fn a_job_that_fails_in_place_is_logged_and_reported_once() {
        use futures_util::FutureExt as _;

        for (how, error) in FAILURES {
            let mut ctx = crate::tests_cfg::app::get_app_context().await;
            ctx.config.workers.mode = WorkerMode::ForegroundBlocking;
            let (seen, _guard) = Seen::by(&mut ctx);
            let run = std::panic::AssertUnwindSafe(fail_later(&ctx, how));
            let result = run.catch_unwind().await;
            assert_eq!(result.is_err(), how == "panic");
            assert!(!matches!(result, Ok(Ok(_))), "the caller gets the failure");
            let errors = seen.errors();
            assert_eq!(errors.len(), 1, "{errors:?}");
            let id = errors[0]["fields"]["job_id"].as_str().unwrap();
            seen.assert_failed_once("FailingJob", id, 1, error);
        }
    }
}
