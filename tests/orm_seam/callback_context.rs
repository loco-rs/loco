//! A model callback reaches the app it runs in, to queue a job or send mail, whatever started
//! the write: a request, a job, a task, spawned work or a test.

use loco_rs::config::WorkerMode;
use loco_rs::jobs::{Job, Json as JobJson};

use super::*;

/// Its `after_commit_in` queues a job and a mail.
#[model(table_name = "seam_rings", callbacks)]
pub struct Ring {
    pub id: Id<Ring>,
    pub name: String,
}

impl Callbacks for Ring {
    async fn after_commit_in(&self, op: Op, _db: &Db) -> loco_orm::Result<()> {
        if matches!(op, Op::Create) {
            let ctx = AppContext::current().map_err(loco_orm::Error::other)?;
            AnswerJob::perform_later(&ctx, &JobJson(self.name.clone()))
                .await
                .map_err(loco_orm::Error::other)?;
            #[cfg(feature = "mailer")]
            {
                use loco_rs::mailer::{Email, Mailer};
                let email = Email {
                    from: Some("seam@example.com".to_string()),
                    to: "ann@example.com".to_string(),
                    subject: self.name.clone(),
                    text: "Ring".to_string(),
                    ..Email::default()
                };
                SeamMailer::deliver_email(&ctx, &email)
                    .await
                    .map_err(loco_orm::Error::other)?;
            }
        }
        Ok(())
    }
}

async fn ring(name: &str) -> loco_orm::Result<Ring> {
    Ring::new().set(Ring::name, name).create().await
}

struct AnswerJob;

impl Job for AnswerJob {
    type Args = JobJson<String>;

    async fn perform(_ctx: &AppContext, _: Self::Args) -> Result<()> {
        Ok(())
    }
}

struct RingJob;

impl Job for RingJob {
    type Args = JobJson<String>;

    async fn perform(_ctx: &AppContext, JobJson(name): Self::Args) -> Result<()> {
        ring(&name).await?;
        Ok(())
    }
}

struct RingTask;

impl loco_rs::task::Task for RingTask {
    fn task(&self) -> loco_rs::task::TaskInfo {
        loco_rs::task::TaskInfo {
            name: "ring".to_string(),
            detail: "Creates a ring".to_string(),
        }
    }

    async fn run(&self, _ctx: &AppContext, _vars: &loco_rs::task::Vars) -> Result<()> {
        ring("task").await?;
        Ok(())
    }
}

struct CreateRings;

impl Change for CreateRings {
    fn change(&self, s: &mut Schema) {
        s.create_table("seam_rings", |t| {
            t.id();
            t.string("name");
        });
    }
}

async fn in_request() -> Result<Response> {
    ring("request").await?;
    format::empty()
}

async fn in_spawned() -> Result<Response> {
    loco_rs::spawn(ring("spawned")).await.unwrap()?;
    format::empty()
}

struct RingApp;

impl Hooks for RingApp {
    fn app_name() -> &'static str {
        "ring"
    }

    async fn boot(
        mode: StartMode,
        environment: &Environment,
        config: Config,
    ) -> Result<BootResult> {
        create_app::<Self>(mode, environment, config).await
    }

    fn routes(routes: &mut RouteSet) {
        routes.post("/request", in_request);
        routes.post("/spawned", in_spawned);
    }

    fn tasks(tasks: &mut Tasks) {
        tasks.register(RingTask);
    }

    fn jobs(jobs: &mut loco_rs::jobs::Jobs) {
        jobs.register::<AnswerJob>();
        jobs.register::<RingJob>();
    }

    fn migrations() -> loco_orm::migrate::Migrations {
        Migrations::new().add(20_240_101_000_001, "create_rings", CreateRings)
    }
}

#[tokio::test]
async fn a_model_callback_queues_a_job_and_a_mail() {
    for mode in [WorkerMode::ForegroundBlocking, WorkerMode::BackgroundQueue] {
        on_each_dialect(|test_db| async {
            let test_db = test_db;
            let app = seam_test::<RingApp>(&test_db, mode.clone())
                .await
                .expect("boot");
            let queued = |name: &str| {
                app.assert_enqueued_with::<AnswerJob>(&JobJson(name.to_string()));
            };
            app.request.post("/request").await.assert_status_ok();
            queued("request");
            app.request.post("/spawned").await.assert_status_ok();
            queued("spawned");
            app.run_task("ring", &[]).await.unwrap();
            queued("task");
            RingJob::perform_later(&app.ctx, &JobJson("job".to_string()))
                .await
                .unwrap();
            app.perform_enqueued_jobs().await.unwrap();
            queued("job");
            app.scope(ring("scope")).await.unwrap();
            queued("scope");
            assert_eq!(app.enqueued_jobs_of::<AnswerJob>().len(), 5);
            #[cfg(feature = "mailer")]
            app.assert_enqueued_emails(5);
            drop(app);
            test_db.drop_db().await;
        })
        .await;
    }
}

#[tokio::test]
async fn app_scope_takes_a_query_as_it_is() {
    on_each_dialect(|test_db| async move {
        let app = seam_test::<RingApp>(&test_db, WorkerMode::BackgroundQueue)
            .await
            .expect("boot");
        app.scope(ring("one")).await.unwrap();
        assert_eq!(app.scope(Ring::count()).await.unwrap(), 1);
        assert_eq!(app.ctx.db.scope(Ring::count()).await.unwrap(), 1);
        let first = app.scope(Ring::query().first()).await.unwrap();
        assert_eq!(first.unwrap().name, "one");
        drop(app);
        test_db.drop_db().await;
    })
    .await;
}

#[tokio::test]
async fn outside_an_app_the_context_is_an_error_that_says_where_it_works() {
    let error = AppContext::current().err().unwrap().to_string();
    assert!(error.contains("no app in scope"), "{error}");
    assert!(error.contains("loco_rs::spawn"), "{error}");
}
