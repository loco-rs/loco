//! A job as an operator sees it: what `cargo loco jobs list` and `jobs show`
//! print, and what the `/_loco/jobs` dashboard renders.

use chrono::{DateTime, Utc};
use serde::Serialize;

use super::{Job, JobData, JobStatus};
use crate::{
    instrumentation::{filter, scrub},
    logger::filter::FILTERED,
};

/// A queued job with its arguments and the last failure, if any.
#[derive(Debug, Clone, Serialize)]
#[non_exhaustive]
pub struct JobView {
    pub id: String,
    pub name: String,
    pub queue: String,
    pub status: JobStatus,
    /// The arguments the job was enqueued with; those named in
    /// `logger.filter_parameters` show as `[FILTERED]`, at any depth, and so do
    /// the text and the headers of a mail or a notification that waits to be
    /// sent: a reset link is in them.
    pub args: JobData,
    /// The request that queued the job, or that queued the job which did.
    pub request_id: Option<String>,
    /// How many runs have failed.
    pub attempts: u32,
    pub last_error: Option<String>,
    /// Recorded when the error or panic carried one (`RUST_BACKTRACE=1` or
    /// `logger.pretty_backtrace`).
    pub backtrace: Option<String>,
    pub priority: i32,
    pub tags: Vec<String>,
    pub run_at: DateTime<Utc>,
    pub created_at: Option<DateTime<Utc>>,
    pub updated_at: Option<DateTime<Utc>>,
}

impl From<&Job> for JobView {
    fn from(job: &Job) -> Self {
        let args = job.args();
        // Failures stored before the filter knew a name are filtered here.
        let clean = |text: &str| scrub::text_about(text, &args);
        let last_error = job.last_error().map(clean);
        Self {
            id: job.id.clone(),
            name: job.name.clone(),
            queue: job.queue_name().to_string(),
            status: job.status.clone(),
            args: hide_message(&job.name, filter::filtered(args)),
            request_id: crate::jobs::envelope_request_id(&job.data).map(ToString::to_string),
            attempts: job.attempts,
            last_error,
            backtrace: job.backtrace.clone(),
            priority: job.priority,
            tags: job.tags.clone().unwrap_or_default(),
            run_at: job.run_at,
            created_at: job.created_at,
            updated_at: job.updated_at,
        }
    }
}

/// `args` without the message, when `job` is one of the framework's that sends
/// a rendered one. Who gets it, and its subject, stay.
fn hide_message(job: &str, mut args: JobData) -> JobData {
    fn hide(value: &mut JobData) {
        match value {
            JobData::Object(fields) => {
                for (name, value) in fields {
                    let empty = value.is_null() || value.as_str().is_some_and(str::is_empty);
                    if !empty && MESSAGE.contains(&name.as_str()) {
                        *value = FILTERED.into();
                    } else {
                        hide(value);
                    }
                }
            }
            JobData::Array(items) => items.iter_mut().for_each(hide),
            _ => {}
        }
    }
    if SENDERS.contains(&job) {
        hide(&mut args);
    }
    args
}

/// The jobs of the framework that send a message rendered before.
const SENDERS: [&str; 4] = [
    "DeliverMailJob",
    "MailerWorker",
    "MultiMailerWorker",
    "NotificationWorker",
];
/// What holds the message, or a credential to send it with, in their arguments.
const MESSAGE: [&str; 7] = [
    "text",
    "html",
    "headers",
    "extra_headers",
    "payload",
    "webhook_url",
    "url",
];

impl JobView {
    /// The first line of the last error, cut to `max` characters.
    #[must_use]
    pub fn error_line(&self, max: usize) -> String {
        let line = self
            .last_error
            .as_deref()
            .and_then(|e| e.lines().next())
            .unwrap_or_default();
        match line.char_indices().nth(max) {
            Some((end, _)) => format!("{}…", &line[..end]),
            None => line.to_string(),
        }
    }
}

#[cfg(all(test, feature = "mailer", feature = "notifications"))]
mod message_tests {
    use super::*;
    use crate::{
        jobs::Job as _,
        mailer::{DeliverMailJob, MailerWorker, MultiEmail, MultiMailerWorker},
        notifications::NotificationWorker,
    };

    #[test]
    fn the_text_of_a_queued_message_is_hidden() {
        let names = [
            DeliverMailJob::job_name(),
            MailerWorker::job_name(),
            MultiMailerWorker::job_name(),
            NotificationWorker::job_name(),
        ];
        assert!(names.iter().all(|name| SENDERS.contains(name)), "{names:?}");

        let mail = MultiEmail {
            to: vec!["ann@example.com".to_string()],
            subject: "Reset".to_string(),
            text: "https://example.com/reset/canary".to_string(),
            extra_headers: [("List-Unsubscribe".to_string(), "canary".to_string())].into(),
            ..MultiEmail::default()
        };
        let mail = serde_json::to_value(mail).unwrap();
        let shown = hide_message("DeliverMailJob", mail.clone());
        assert!(!shown.to_string().contains("canary"), "{shown}");
        assert_eq!(shown["to"][0], "ann@example.com");
        assert_eq!(shown["subject"], "Reset");
        assert_eq!(shown["html"], "");
        assert_eq!(hide_message("ReportJob", mail.clone()), mail);

        let notice = serde_json::json!({
            "id": "1", "event": "signup",
            "target": { "channel": "slack", "webhook_url": "canary", "payload": { "a": "canary" } },
        });
        let shown = hide_message("NotificationWorker", notice);
        assert!(!shown.to_string().contains("canary"), "{shown}");
        assert_eq!(shown["event"], "signup");
    }
}

#[cfg(all(test, any(feature = "sqlite", feature = "postgres")))]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::{
        bgworker::{JobFilter, Queue},
        jobs::Json,
    };

    struct Explode;

    impl crate::jobs::Job for Explode {
        type Args = Json<i64>;
        async fn perform(_ctx: &crate::app::AppContext, Json(id): Json<i64>) -> crate::Result<()> {
            Err(crate::Error::string(&format!("post {id} is gone")))
        }
    }

    /// Runs the queue's workers until the job `id` leaves the queue.
    async fn run_until_failed(queue: std::sync::Arc<Queue>, id: &str) -> Job {
        let worker = queue.clone();
        let run = tokio::spawn(async move { worker.run(vec![]).await });
        for _ in 0..100 {
            tokio::time::sleep(Duration::from_millis(100)).await;
            let job = queue.get_job(id).await.unwrap().unwrap();
            if job.status == JobStatus::Failed {
                queue.shutdown().unwrap();
                run.await.unwrap().unwrap();
                return job;
            }
        }
        panic!("the job did not fail");
    }

    async fn lists_and_shows(queue: Queue) {
        let queue = std::sync::Arc::new(queue);
        queue.setup().await.unwrap();
        queue.clear().await.unwrap();
        let ctx = crate::tests_cfg::app::get_app_context().await;
        queue.register_job::<Explode>(&ctx).await.unwrap();

        let id = queue
            .enqueue("Explode".to_string(), None, 7, None, None)
            .await
            .unwrap()
            .unwrap();

        let view = JobView::from(&run_until_failed(queue.clone(), &id).await);
        assert_eq!(view.queue, "default");
        assert_eq!(
            view.args,
            serde_json::json!(7),
            "a failure keeps the arguments"
        );
        assert_eq!(view.attempts, 1);
        assert_eq!(view.request_id, None);
        assert!(view.last_error.unwrap().contains("post 7 is gone"));

        let failed = JobFilter {
            status: Some(vec![JobStatus::Failed]),
            queue: Some("default".to_string()),
            limit: Some(10),
            ..JobFilter::default()
        };
        assert_eq!(queue.list_jobs(&failed).await.unwrap().len(), 1);
        let mut ctx = ctx;
        ctx.config.workers.mode = crate::config::WorkerMode::BackgroundQueue;
        ctx.queue_provider = Some(queue.clone());
        let id = crate::bgworker::execution::tests::fail_later(&ctx, "err")
            .await
            .unwrap();
        let requested = JobView::from(&queue.get_job(&id).await.unwrap().unwrap());
        assert_eq!(requested.request_id.as_deref(), Some("4f1c"));
        assert_eq!(requested.args, serde_json::json!("err"));

        assert!(queue.get_job("nope").await.unwrap().is_none());
    }

    #[cfg(feature = "sqlite")]
    #[tokio::test]
    async fn sqlite_lists_and_shows_jobs() {
        let dir = tree_fs::TreeBuilder::default().drop(true).create().unwrap();
        let config = serde_json::from_value(serde_json::json!({
            "uri": format!("sqlite://{}?mode=rwc", dir.root.join("queue.sqlite").display()),
        }))
        .unwrap();
        lists_and_shows(
            crate::bgworker::sqlt::create_provider(&config, std::time::Duration::from_secs(5))
                .await
                .unwrap(),
        )
        .await;
    }

    #[cfg(feature = "postgres")]
    #[tokio::test]
    async fn postgres_lists_and_shows_jobs() {
        let (url, _container) = crate::tests_cfg::postgres::setup_postgres_database().await;
        let config = serde_json::from_value(serde_json::json!({ "uri": url })).unwrap();
        lists_and_shows(
            crate::bgworker::pg::create_provider(&config, std::time::Duration::from_secs(5))
                .await
                .unwrap(),
        )
        .await;
    }
}
