//! A job as an operator sees it: what `cargo loco jobs list` and `jobs show`
//! print, and what the `/_loco/jobs` dashboard renders.

use chrono::{DateTime, Utc};
use serde::Serialize;

use super::{Job, JobData, JobStatus};

/// A queued job with its arguments and the last failure, if any.
#[derive(Debug, Clone, Serialize)]
#[non_exhaustive]
pub struct JobView {
    pub id: String,
    pub name: String,
    pub queue: String,
    pub status: JobStatus,
    /// The arguments the job was enqueued with.
    pub args: JobData,
    /// How many runs have failed.
    pub attempts: u32,
    pub last_error: Option<String>,
    /// Recorded when the error or panic carried one (`RUST_BACKTRACE=1`).
    pub backtrace: Option<String>,
    pub priority: i32,
    pub tags: Vec<String>,
    pub run_at: DateTime<Utc>,
    pub created_at: Option<DateTime<Utc>>,
    pub updated_at: Option<DateTime<Utc>>,
}

impl From<&Job> for JobView {
    fn from(job: &Job) -> Self {
        Self {
            id: job.id.clone(),
            name: job.name.clone(),
            queue: job.queue_name().to_string(),
            status: job.status.clone(),
            args: job.args(),
            attempts: job.attempts,
            last_error: job.error().map(str::to_string),
            backtrace: job.backtrace.clone(),
            priority: job.priority,
            tags: job.tags.clone().unwrap_or_default(),
            run_at: job.run_at,
            created_at: job.created_at,
            updated_at: job.updated_at,
        }
    }
}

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

#[cfg(all(test, any(feature = "sqlite", feature = "postgres")))]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::{
        app::AppContext,
        bgworker::{BackgroundWorker, JobQuery, Queue},
    };

    struct Explode;

    #[async_trait::async_trait]
    impl BackgroundWorker<i64> for Explode {
        fn build(_ctx: &AppContext) -> Self {
            Self
        }
        async fn perform(&self, id: i64) -> crate::Result<()> {
            Err(crate::Error::string(&format!("post {id} is gone")))
        }
    }

    /// Runs the queue's workers until the job `id` leaves the queue.
    async fn run_until_failed(queue: std::sync::Arc<Queue>, id: &str) -> Job {
        let worker = queue.clone();
        let run = tokio::spawn(async move { worker.run(vec![]).await });
        for _ in 0..100 {
            tokio::time::sleep(Duration::from_millis(100)).await;
            let job = queue.find_job(id).await.unwrap().unwrap();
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
        queue.register(Explode).await.unwrap();

        let mailed = queue
            .enqueue(
                "Explode".to_string(),
                Some("mailers".to_string()),
                7,
                None,
                None,
            )
            .await
            .unwrap()
            .unwrap();
        let plain = queue
            .enqueue("Other".to_string(), None, 8, Some(vec!["x".into()]), None)
            .await
            .unwrap()
            .unwrap();

        let on = |queue_name: &str| JobQuery {
            queue: Some(queue_name.to_string()),
            ..JobQuery::default()
        };
        let ids = |jobs: Vec<Job>| jobs.into_iter().map(|j| j.id).collect::<Vec<_>>();
        assert_eq!(
            ids(queue.find_jobs(&on("mailers")).await.unwrap()),
            std::slice::from_ref(&mailed)
        );
        assert_eq!(
            ids(queue.find_jobs(&on("default")).await.unwrap()),
            std::slice::from_ref(&plain)
        );

        let job = run_until_failed(queue.clone(), &mailed).await;
        let view = JobView::from(&job);
        assert_eq!(view.queue, "mailers");
        assert_eq!(
            view.args,
            serde_json::json!(7),
            "a failure keeps the arguments"
        );
        assert_eq!(view.attempts, 1);
        assert!(view.last_error.unwrap().contains("post 7 is gone"));

        let failed = JobQuery {
            status: Some(vec![JobStatus::Failed]),
            limit: Some(10),
            ..JobQuery::default()
        };
        assert_eq!(ids(queue.find_jobs(&failed).await.unwrap()), [mailed]);
        assert_eq!(
            queue.find_jobs(&JobQuery::default()).await.unwrap().len(),
            2
        );
        assert!(queue.find_job("nope").await.unwrap().is_none());
        assert_eq!(queue.find_job(&plain).await.unwrap().unwrap().id, plain);
    }

    #[cfg(feature = "sqlite")]
    #[tokio::test]
    async fn a_named_queue_job_is_enqueued_into_a_table_from_before_the_column() {
        let dir = tree_fs::TreeBuilder::default().drop(true).create().unwrap();
        let config = serde_json::from_value(serde_json::json!({
            "uri": format!("sqlite://{}?mode=rwc", dir.root.join("old.sqlite").display()),
        }))
        .unwrap();
        let queue = crate::bgworker::sqlt::create_provider(&config)
            .await
            .unwrap();
        let pool = sqlx::SqlitePool::connect(&config.uri).await.unwrap();
        sqlx::query(
            "CREATE TABLE sqlt_loco_queue (id TEXT PRIMARY KEY, name TEXT, task_data JSON, \
             status TEXT DEFAULT 'queued', run_at TIMESTAMP, interval INTEGER, \
             created_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP, \
             updated_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP, tags JSON, \
             priority INTEGER DEFAULT 0)",
        )
        .execute(&pool)
        .await
        .unwrap();

        let id = queue
            .enqueue(
                "Mail".to_string(),
                Some("mailer".to_string()),
                1,
                None,
                None,
            )
            .await
            .unwrap();
        assert!(id.is_some());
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
            crate::bgworker::sqlt::create_provider(&config)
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
        lists_and_shows(crate::bgworker::pg::create_provider(&config).await.unwrap()).await;
    }
}
