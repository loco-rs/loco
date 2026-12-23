//! A request or task that leaves a transaction open: its `after_rollback` callbacks run in the context
//! it had, what they fail with goes to `ctx.errors`, and the process waits for them.

use std::sync::{Arc, Mutex};

use loco_rs::boot::{run_task, start, ServeParams};
use loco_rs::controller::middleware::timeout::TimeOut;
use loco_rs::error_reporter::{ErrorReport, ErrorSink};

use super::*;

/// The slugs whose `after_rollback` ran, with a path it built from the route table.
static UNDONE: Mutex<Vec<(String, String)>> = Mutex::new(Vec::new());

fn undone(slug: &str) -> Vec<String> {
    let undone = UNDONE.lock().unwrap();
    let of = undone.iter().filter(|(s, _)| s == slug);
    of.map(|(_, path)| path.clone()).collect()
}

/// Saves a note, then never ends: the timeout middleware drops it.
pub async fn stuck(Path(slug): Path<String>) -> Result<Response> {
    transaction(async |tx| {
        let note = Note::new().set(Note::slug, &*slug);
        note.set(Note::title, "Stuck").create().await?;
        tx.after_rollback(move || {
            let path = path(show, 7).unwrap();
            UNDONE.lock().unwrap().push((slug, path));
            panic!("the callback panics");
        });
        std::future::pending::<Result<Response>>().await
    })
    .await
}

/// Leaves a transaction open.
pub struct LeaveOpen;

impl loco_rs::task::Task for LeaveOpen {
    fn task(&self) -> loco_rs::task::TaskInfo {
        loco_rs::task::TaskInfo {
            name: "leave_open".to_string(),
            detail: "Drops a transaction".to_string(),
        }
    }

    async fn run(&self, ctx: &AppContext, vars: &loco_rs::task::Vars) -> Result<()> {
        let slug = vars.cli_arg("slug")?.to_string();
        let tx = ctx.db.begin().await?;
        tx.after_rollback(move || UNDONE.lock().unwrap().push((slug, String::new())));
        Ok(())
    }
}

#[derive(Clone, Default)]
struct Kept(Arc<Mutex<Vec<ErrorReport>>>);

impl ErrorSink for Kept {
    fn name(&self) -> &'static str {
        "kept"
    }
    fn report(&self, report: &ErrorReport) {
        self.0.lock().unwrap().push(report.clone());
    }
}

#[tokio::test]
async fn a_request_that_timed_out_runs_its_rollback_callbacks() {
    on_each_dialect(|test_db| async move {
        let mut config = test_db.config();
        config.errors.sinks = vec!["kept".to_string()];
        config.database.max_connections = 1;
        config.server.middlewares.timeout_request = Some(TimeOut {
            enable: true,
            timeout: 200,
        });
        let boot = SeamApp::boot(StartMode::ServerOnly, &Environment::Test, config)
            .await
            .expect("boot");
        let ctx = boot.app_context;
        let kept = Kept::default();
        ctx.errors.register(kept.clone());
        let server = TestServer::new(boot.router.expect("a router")).expect("test server");

        let slug = format!("stuck-{}", COUNTER.fetch_add(1, Ordering::SeqCst));
        let path = format!("/stuck/{slug}");
        let answer = server.post(&path).await;
        assert_eq!(answer.status_code(), StatusCode::REQUEST_TIMEOUT);

        ctx.db.finish_callbacks().await;
        assert_eq!(undone(&slug), ["/notes/7"]);
        assert_eq!(Note::query().count().on(&ctx.db).await.unwrap(), 0);
        let reports = std::mem::take(&mut *kept.0.lock().unwrap());
        let callback: Vec<_> = reports
            .iter()
            .filter(|r| r.message.contains("the callback panics"))
            .collect();
        assert_eq!(callback.len(), 1, "{reports:?}");
        assert_eq!(callback[0].context["path"], path);

        ctx.db.close().await;
        test_db.drop_db().await;
    })
    .await;
}

#[tokio::test]
async fn a_task_waits_for_its_rollback_callbacks() {
    on_each_dialect(|test_db| async move {
        let (ctx, _server) = boot(&test_db).await;
        let slug = format!("open-{}", COUNTER.fetch_add(1, Ordering::SeqCst));
        let vars = loco_rs::task::Vars::from_cli_args(vec![("slug".to_string(), slug.clone())]);
        run_task::<SeamApp>(&ctx, Some(&"leave_open".to_string()), &vars)
            .await
            .expect("the task");
        assert_eq!(undone(&slug).len(), 1);
        ctx.db.close().await;
        test_db.drop_db().await;
    })
    .await;
}

/// `start` returns once the callbacks of what was cut short have run.
#[tokio::test]
async fn shutdown_waits_for_rollback_callbacks() {
    on_each_dialect(|test_db| async move {
        let boot = SeamApp::boot(StartMode::ServerOnly, &Environment::Test, test_db.config())
            .await
            .expect("boot");
        let boot = BootResult {
            router: None,
            ..boot
        };
        let ctx = boot.app_context.clone();
        let slug = format!("exit-{}", COUNTER.fetch_add(1, Ordering::SeqCst));
        let tx = ctx.db.begin().await.unwrap();
        let ran = slug.clone();
        tx.after_rollback(move || UNDONE.lock().unwrap().push((ran, String::new())));
        drop(tx);
        let serve = ServeParams {
            port: 0,
            binding: "localhost".to_string(),
        };
        start::<SeamApp>(boot, serve, true).await.unwrap();
        assert_eq!(undone(&slug).len(), 1);
        ctx.db.close().await;
        test_db.drop_db().await;
    })
    .await;
}
