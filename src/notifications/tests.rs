use std::sync::{Arc, Mutex};

use axum::{
    body::Bytes,
    http::{HeaderMap, StatusCode, Uri},
};
use serde::Serialize;

use super::*;
use crate::config::{Notifications, SlackNotifications, WebhookNotifications, WorkerMode};

#[derive(Debug, Clone)]
struct Received {
    path: String,
    headers: HeaderMap,
    body: Vec<u8>,
}

impl Received {
    fn json(&self) -> Value {
        serde_json::from_slice(&self.body).expect("request body is JSON")
    }

    fn header(&self, name: &str) -> Option<String> {
        self.headers
            .get(name)
            .map(|v| v.to_str().unwrap().to_string())
    }
}

type Log = Arc<Mutex<Vec<Received>>>;

/// A local HTTP server that records every request and answers `status`.
async fn mock_server(status: StatusCode) -> (String, Log) {
    let log: Log = Arc::default();
    let recorder = log.clone();
    let app = axum::Router::new().fallback(move |uri: Uri, headers: HeaderMap, body: Bytes| {
        let recorder = recorder.clone();
        async move {
            recorder.lock().unwrap().push(Received {
                path: uri.path().to_string(),
                headers,
                body: body.to_vec(),
            });
            status
        }
    });
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    (format!("http://{addr}"), log)
}

fn requests(log: &Log) -> Vec<Received> {
    log.lock().unwrap().clone()
}

#[derive(Serialize)]
struct QueuePaused {
    by: String,
    reason: String,
    #[serde(skip)]
    to: Vec<Channel>,
}

impl QueuePaused {
    fn to(to: Vec<Channel>) -> Self {
        Self {
            by: "ana".to_string(),
            reason: "deploy freeze".to_string(),
            to,
        }
    }
}

impl Notifier for QueuePaused {
    fn message(&self) -> Message {
        Message::new(format!("Queue paused by {}", self.by))
            .body(&self.reason)
            .field("repo", "acme/web")
            .url("https://example.com/queue?a=1&b=2")
    }

    fn channels(&self, _ctx: &AppContext) -> Vec<Channel> {
        self.to.clone()
    }
}

async fn context(notifications: Option<Notifications>) -> AppContext {
    let mut ctx = crate::tests_cfg::app::get_app_context().await;
    // The test config runs jobs inline, so a delivery completes before
    // `deliver_later` returns and the mock server has seen it.
    assert_eq!(ctx.config.workers.mode, WorkerMode::ForegroundBlocking);
    // The mock servers listen on loopback, which the outbound guard refuses
    // by default.
    let mut notifications = notifications.unwrap_or_default();
    if notifications.outbound == crate::net::OutboundGuard::default() {
        notifications.outbound.allow = vec!["127.0.0.1".to_string()];
    }
    ctx.config.notifications = Some(notifications);
    ctx
}

/// A context with the default outbound guard, as a production app has.
async fn guarded_context() -> AppContext {
    let mut ctx = context(None).await;
    if let Some(n) = ctx.config.notifications.as_mut() {
        n.outbound = crate::net::OutboundGuard::default();
    }
    ctx
}

#[tokio::test]
async fn loopback_destinations_are_refused_by_default() {
    let (base, log) = mock_server(StatusCode::OK).await;
    let port = base.rsplit(':').next().unwrap();
    let ctx = guarded_context().await;

    let report = QueuePaused::to(vec![
        // IP literal: refused before sending.
        Channel::slack_url(format!("{base}/s")),
        Channel::webhook_url(format!("{base}/w")),
        // A name resolving to loopback: refused when it resolves.
        Channel::webhook_url(format!("http://localhost:{port}/w")),
    ])
    .deliver_later(&ctx)
    .await;

    // Refusals are permanent: logged, counted as failed, not retried.
    assert_eq!(report.failed, 3);
    assert_eq!(report.accepted, 0);
    assert!(requests(&log).is_empty(), "{:?}", requests(&log));
}

#[tokio::test]
async fn loopback_is_refused_without_a_notifications_block() {
    let (base, log) = mock_server(StatusCode::OK).await;
    let mut ctx = crate::tests_cfg::app::get_app_context().await;
    ctx.config.notifications = None;

    let report = QueuePaused::to(vec![
        Channel::slack_url(format!("{base}/s")),
        Channel::webhook_url(format!("{base}/w")),
    ])
    .deliver_later(&ctx)
    .await;

    assert_eq!(report.failed, 2);
    assert!(requests(&log).is_empty(), "{:?}", requests(&log));
}

#[tokio::test]
async fn invalid_urls_are_dropped_not_retried() {
    let ctx = guarded_context().await;
    let report = QueuePaused::to(vec![
        Channel::webhook_url("not a url"),
        Channel::slack_url("mailto:ops@example.com"),
    ])
    .deliver_later(&ctx)
    .await;
    assert_eq!(report.failed, 2);
    assert_eq!(report.accepted, 0);
}

#[tokio::test]
async fn deliver_now_reports_a_refused_destination_as_an_error() {
    let (base, log) = mock_server(StatusCode::OK).await;
    let ctx = guarded_context().await;
    let err = QueuePaused::to(vec![Channel::webhook_url(format!("{base}/w"))])
        .deliver_now(&ctx)
        .await
        .expect_err("a refused destination is a failure");
    assert!(
        err.to_string()
            .contains("refused by notifications.outbound"),
        "{err}"
    );
    assert!(requests(&log).is_empty(), "{:?}", requests(&log));
}

#[tokio::test]
async fn allowed_hosts_reach_private_destinations() {
    let (base, log) = mock_server(StatusCode::OK).await;
    let port = base.rsplit(':').next().unwrap();
    let ctx = context(Some(Notifications {
        outbound: crate::net::OutboundGuard {
            allow_private: false,
            allow: vec!["localhost".to_string()],
        },
        ..Notifications::default()
    }))
    .await;

    QueuePaused::to(vec![
        Channel::webhook_url(format!("http://localhost:{port}/by-name")),
        // Not on the list.
        Channel::webhook_url(format!("{base}/by-ip")),
    ])
    .deliver_later(&ctx)
    .await;

    let paths: Vec<String> = requests(&log).into_iter().map(|r| r.path).collect();
    assert_eq!(paths, vec!["/by-name"]);
}

#[tokio::test]
async fn allow_private_turns_the_guard_off() {
    let (base, log) = mock_server(StatusCode::OK).await;
    let ctx = context(Some(Notifications {
        outbound: crate::net::OutboundGuard::allow_all(),
        ..Notifications::default()
    }))
    .await;

    QueuePaused::to(vec![Channel::webhook_url(format!("{base}/w"))])
        .deliver_later(&ctx)
        .await;

    assert_eq!(requests(&log).len(), 1);
}

#[test]
fn event_defaults_to_snake_case_type_name() {
    assert_eq!(QueuePaused::event(), "queue_paused");
}

#[test]
fn slack_payload_escapes_mrkdwn_control_characters() {
    let payload = slack::payload(&Message::new("<!channel> & co").body("a <b>"));
    assert_eq!(payload["text"], "*&lt;!channel&gt; &amp; co*\na &lt;b&gt;");
}

#[tokio::test]
async fn slack_posts_a_text_message_to_an_explicit_url() {
    let (base, log) = mock_server(StatusCode::OK).await;
    let ctx = context(None).await;

    let report = QueuePaused::to(vec![Channel::slack_url(format!("{base}/hooks/T1"))])
        .deliver_later(&ctx)
        .await;

    assert_eq!(
        report,
        Report {
            accepted: 1,
            skipped: 0,
            failed: 0
        }
    );
    let reqs = requests(&log);
    assert_eq!(reqs.len(), 1);
    assert_eq!(reqs[0].path, "/hooks/T1");
    assert_eq!(
        reqs[0].json(),
        json!({"text": "*Queue paused by ana*\ndeploy freeze\n*repo:* acme/web\n<https://example.com/queue?a=1&b=2|Open>"})
    );
}

#[tokio::test]
async fn slack_default_channel_uses_the_configured_url() {
    let (base, log) = mock_server(StatusCode::OK).await;
    let ctx = context(Some(Notifications {
        slack: Some(SlackNotifications {
            webhook_url: format!("{base}/configured"),
        }),
        ..Notifications::default()
    }))
    .await;

    let report = QueuePaused::to(vec![Channel::slack()])
        .deliver_later(&ctx)
        .await;

    assert_eq!(report.accepted, 1);
    assert_eq!(requests(&log)[0].path, "/configured");
}

#[tokio::test]
async fn unconfigured_channels_are_skipped_not_failed() {
    let ctx = context(Some(Notifications {
        slack: Some(SlackNotifications {
            // What `get_env(name="SLACK_WEBHOOK_URL", default="")` renders to.
            webhook_url: String::new(),
        }),
        ..Notifications::default()
    }))
    .await;

    let report = QueuePaused::to(vec![
        Channel::slack(),
        Channel::webhook(),
        Channel::slack_url(""),
    ])
    .deliver_later(&ctx)
    .await;

    assert_eq!(
        report,
        Report {
            accepted: 0,
            skipped: 3,
            failed: 0
        }
    );
}

#[tokio::test]
async fn webhook_posts_the_event_envelope_unsigned() {
    let (base, log) = mock_server(StatusCode::NO_CONTENT).await;
    let ctx = context(None).await;

    let report = QueuePaused::to(vec![
        Channel::webhook_url(format!("{base}/in")).header("Authorization", "Bearer t0ken")
    ])
    .deliver_later(&ctx)
    .await;

    assert_eq!(report.accepted, 1);
    let req = &requests(&log)[0];
    let body = req.json();
    assert_eq!(body["event"], "queue_paused");
    assert_eq!(body["title"], "Queue paused by ana");
    assert_eq!(body["body"], "deploy freeze");
    assert_eq!(
        body["fields"],
        json!([{"name": "repo", "value": "acme/web"}])
    );
    assert_eq!(
        body["data"],
        json!({"by": "ana", "reason": "deploy freeze"})
    );
    assert_eq!(req.header("x-loco-event").as_deref(), Some("queue_paused"));
    assert_eq!(
        req.header("x-loco-delivery"),
        body["id"].as_str().map(String::from)
    );
    assert_eq!(req.header("authorization").as_deref(), Some("Bearer t0ken"));
    assert_eq!(
        req.header("content-type").as_deref(),
        Some("application/json")
    );
    assert!(req.header("x-loco-timestamp").is_some());
    assert!(req.header("x-loco-signature").is_none());
}

#[tokio::test]
async fn signed_webhook_carries_a_verifiable_signature() {
    let (base, log) = mock_server(StatusCode::OK).await;
    let ctx = context(None).await;

    QueuePaused::to(vec![
        Channel::webhook_url(format!("{base}/in")).signed("whsec")
    ])
    .deliver_later(&ctx)
    .await;

    let req = &requests(&log)[0];
    let timestamp = req.header("x-loco-timestamp").unwrap();
    let signature = req.header("x-loco-signature").unwrap();
    assert!(webhook::verify_signature(
        "whsec", &timestamp, &req.body, &signature
    ));
    assert!(!webhook::verify_signature(
        "wrong", &timestamp, &req.body, &signature
    ));
}

#[tokio::test]
async fn default_webhook_uses_config_secret_and_headers_without_queueing_them() {
    let (base, log) = mock_server(StatusCode::OK).await;
    let ctx = context(Some(Notifications {
        webhook: Some(WebhookNotifications {
            url: format!("{base}/configured"),
            secret: Some("config-secret".to_string()),
            headers: BTreeMap::from([("X-Team".to_string(), "core".to_string())]),
        }),
        ..Notifications::default()
    }))
    .await;
    let notifier = QueuePaused::to(vec![Channel::webhook()]);

    // The job payload names no URL or secret: both are read from config when
    // the job runs, so they never land in the queue table.
    let (deliveries, _) = notifier.deliveries(&ctx).unwrap();
    let job = serde_json::to_string(&deliveries).unwrap();
    assert!(!job.contains("config-secret"), "{job}");
    assert!(!job.contains("/configured"), "{job}");
    assert_eq!(
        serde_json::from_str::<Vec<Delivery>>(&job).unwrap(),
        deliveries
    );

    notifier.deliver_later(&ctx).await;
    let req = &requests(&log)[0];
    assert_eq!(req.path, "/configured");
    assert_eq!(req.header("x-team").as_deref(), Some("core"));
    assert!(webhook::verify_signature(
        "config-secret",
        &req.header("x-loco-timestamp").unwrap(),
        &req.body,
        &req.header("x-loco-signature").unwrap()
    ));
}

#[tokio::test]
async fn explicit_webhook_url_never_gets_the_configured_secret() {
    let (base, log) = mock_server(StatusCode::OK).await;
    let ctx = context(Some(Notifications {
        webhook: Some(WebhookNotifications {
            url: "http://127.0.0.1:1/unused".to_string(),
            secret: Some("config-secret".to_string()),
            headers: BTreeMap::new(),
        }),
        ..Notifications::default()
    }))
    .await;

    QueuePaused::to(vec![Channel::webhook_url(format!("{base}/third-party"))])
        .deliver_later(&ctx)
        .await;

    assert!(requests(&log)[0].header("x-loco-signature").is_none());
}

#[cfg(feature = "mailer")]
#[tokio::test]
async fn email_goes_through_the_app_mailer() {
    let mut ctx = context(Some(Notifications {
        email: Some(crate::config::EmailNotifications {
            to: vec!["ops@example.com".to_string()],
            from: Some("Alerts <alerts@example.com>".to_string()),
        }),
        ..Notifications::default()
    }))
    .await;
    ctx.mailer = crate::mailer::EmailSender::stub();

    let report = QueuePaused::to(vec![
        Channel::email(),
        Channel::email_to("dev@example.com").and_to("lead@example.com"),
    ])
    .deliver_later(&ctx)
    .await;

    assert_eq!(report.accepted, 2);
    let deliveries = ctx.mailer.deliveries();
    assert_eq!(deliveries.count, 2);
    let configured = &deliveries.messages[0];
    assert!(configured.contains("To: ops@example.com"), "{configured}");
    assert!(
        configured.contains("From: Alerts <alerts@example.com>"),
        "{configured}"
    );
    assert!(
        configured.contains("Subject: Queue paused by ana"),
        "{configured}"
    );
    assert!(configured.contains("repo: acme/web"), "{configured}");
    assert!(deliveries.messages[1].contains("lead@example.com"));
}

#[cfg(feature = "mailer")]
#[tokio::test]
async fn email_without_a_mailer_fails_that_channel_only() {
    let (base, log) = mock_server(StatusCode::OK).await;
    let ctx = context(None).await;
    assert!(!ctx.mailer.is_configured());

    let report = QueuePaused::to(vec![
        Channel::email_to("ops@example.com"),
        Channel::slack_url(format!("{base}/s")),
    ])
    .deliver_later(&ctx)
    .await;

    assert_eq!((report.accepted, report.failed), (1, 1));
    assert_eq!(requests(&log).len(), 1);
}

#[tokio::test]
async fn a_failing_channel_does_not_fail_the_caller_or_the_other_channels() {
    let (broken, broken_log) = mock_server(StatusCode::INTERNAL_SERVER_ERROR).await;
    let (healthy, healthy_log) = mock_server(StatusCode::OK).await;
    let ctx = context(None).await;

    let report = QueuePaused::to(vec![
        Channel::slack_url(format!("{broken}/s")),
        // Nothing listens on port 1: a connection error, not an HTTP one.
        Channel::webhook_url("http://127.0.0.1:1/down"),
        Channel::webhook_url(format!("{healthy}/w")),
    ])
    .deliver_later(&ctx)
    .await;

    assert_eq!(
        report,
        Report {
            accepted: 1,
            skipped: 0,
            failed: 2
        }
    );
    assert_eq!(requests(&broken_log).len(), 1);
    assert_eq!(requests(&healthy_log).len(), 1);
}

#[tokio::test]
async fn enqueue_failure_is_reported_not_returned() {
    let mut ctx = context(None).await;
    // Queue mode with no queue provider: every enqueue errors.
    ctx.config.workers.mode = WorkerMode::BackgroundQueue;
    assert!(ctx.queue_provider.is_none());

    let report = QueuePaused::to(vec![Channel::slack_url("http://127.0.0.1:1/s")])
        .deliver_later(&ctx)
        .await;

    assert_eq!(report.failed, 1);
}

#[tokio::test]
async fn deliver_now_returns_failures_without_leaking_the_url() {
    let (base, log) = mock_server(StatusCode::OK).await;
    let ctx = context(None).await;

    let err = QueuePaused::to(vec![
        Channel::slack_url("http://127.0.0.1:1/services/SECRET-TOKEN"),
        Channel::slack_url(format!("{base}/ok")),
    ])
    .deliver_now(&ctx)
    .await
    .expect_err("one channel is down");

    let msg = err.to_string();
    assert!(msg.contains("slack"), "{msg}");
    assert!(!msg.contains("SECRET-TOKEN"), "{msg}");
    // The healthy channel was still tried.
    assert_eq!(requests(&log).len(), 1);
}

#[tokio::test]
async fn non_2xx_slack_answer_is_an_error_so_the_queue_retries() {
    let (base, _log) = mock_server(StatusCode::TOO_MANY_REQUESTS).await;
    let ctx = context(None).await;

    let err = NotificationWorker::perform(
        &ctx,
        Json(Delivery {
            id: "d1".to_string(),
            event: "queue_paused".to_string(),
            target: Target::Slack {
                webhook_url: Some(format!("{base}/s")),
                payload: json!({"text": "hi"}),
            },
        }),
    )
    .await
    .expect_err("429 must fail the job");
    assert!(err.to_string().contains("429"), "{err}");
}

#[tokio::test]
async fn permanent_4xx_answer_fails_the_job() {
    let (base, log) = mock_server(StatusCode::NOT_FOUND).await;
    let ctx = context(None).await;

    let err = NotificationWorker::perform(
        &ctx,
        Json(Delivery {
            id: "d1".to_string(),
            event: "queue_paused".to_string(),
            target: Target::Slack {
                webhook_url: Some(format!("{base}/SECRET-TOKEN")),
                payload: json!({"text": "hi"}),
            },
        }),
    )
    .await
    .expect_err("nothing was delivered");
    assert_eq!(err.to_string(), "slack answered 404 Not Found");
    assert!(crate::bgworker::Permanent::is(&err), "no retry can help");
    assert_eq!(requests(&log).len(), 1);
}

/// Every channel is tried, and the error names each that failed, with the
/// status and no URL.
#[tokio::test]
async fn an_answer_that_is_no_success_is_a_failure_of_its_channel() {
    let (gone, _) = mock_server(StatusCode::NOT_FOUND).await;
    let (moved, _) = mock_server(StatusCode::NOT_MODIFIED).await;
    let (healthy, log) = mock_server(StatusCode::OK).await;
    let ctx = context(None).await;
    let notice = QueuePaused::to(vec![
        Channel::slack_url(format!("{gone}/SECRET-TOKEN")),
        Channel::webhook_url(format!("{moved}/SECRET-TOKEN")),
        Channel::webhook_url(format!("{healthy}/w")),
    ]);

    let err = notice.deliver_now(&ctx).await.expect_err("two failed");
    let err = err.to_string();
    assert!(err.contains("slack: answered 404"), "{err}");
    assert!(err.contains("304"), "{err}");
    assert!(!err.contains("SECRET-TOKEN"), "{err}");
    assert_eq!(requests(&log).len(), 1);

    let report = notice.deliver_later(&ctx).await;
    assert_eq!((report.accepted, report.failed), (1, 2));
}

#[tokio::test]
async fn a_channel_that_cannot_be_rendered_does_not_stop_the_others() {
    #[derive(Serialize)]
    struct NoEmail(String);

    impl Notifier for NoEmail {
        fn message(&self) -> Message {
            Message::new("Hello")
        }
        fn channels(&self, _ctx: &AppContext) -> Vec<Channel> {
            vec![
                Channel::email_to("ops@example.com"),
                Channel::webhook_url(&self.0),
            ]
        }
        fn email(&self, _message: &Message) -> Result<EmailContent> {
            Err(Error::string("no template"))
        }
    }

    let (base, log) = mock_server(StatusCode::OK).await;
    let ctx = context(None).await;
    let notice = NoEmail(format!("{base}/w"));

    let report = notice.deliver_later(&ctx).await;
    assert_eq!((report.accepted, report.failed), (1, 1));
    assert_eq!(requests(&log).len(), 1);

    let err = notice.deliver_now(&ctx).await.expect_err("the email");
    assert!(err.to_string().contains("email: no template"), "{err}");
    assert_eq!(requests(&log).len(), 2);
}

#[tokio::test]
async fn user_headers_cannot_override_loco_headers() {
    let (base, log) = mock_server(StatusCode::OK).await;
    let ctx = context(None).await;

    QueuePaused::to(vec![Channel::webhook_url(format!("{base}/h"))
        .signed("s3cret")
        .header("x-loco-signature", "forged")
        .header("X-LOCO-EVENT", "forged")
        .header("X-Team", "core")])
    .deliver_later(&ctx)
    .await;

    let req = &requests(&log)[0];
    assert_eq!(req.header("x-team").as_deref(), Some("core"));
    assert_eq!(req.header("x-loco-event").as_deref(), Some("queue_paused"));
    assert!(webhook::verify_signature(
        "s3cret",
        &req.header("x-loco-timestamp").unwrap(),
        &req.body,
        &req.header("x-loco-signature").unwrap()
    ));
}

#[test]
fn debug_output_hides_secrets() {
    let channel = Channel::webhook_url("https://example.com/h")
        .signed("WEBHOOKSECRET")
        .header("Authorization", "Bearer HEADERSECRET");
    let slack = Channel::slack_url("https://hooks.slack.test/SLACKSECRET");
    let target = Target::Webhook {
        url: None,
        secret: Some("WEBHOOKSECRET".to_string()),
        headers: BTreeMap::from([(
            "Authorization".to_string(),
            "Bearer HEADERSECRET".to_string(),
        )]),
        payload: json!({}),
    };
    let delivery = Delivery {
        id: "d1".to_string(),
        event: "e".to_string(),
        target: Target::Slack {
            webhook_url: Some("https://hooks.slack.test/SLACKSECRET".to_string()),
            payload: json!({}),
        },
    };
    let dump = format!("{channel:?} {slack:?} {target:?} {delivery:?}");
    for secret in ["WEBHOOKSECRET", "HEADERSECRET", "SLACKSECRET"] {
        assert!(!dump.contains(secret), "{secret} leaked: {dump}");
    }
}

#[tokio::test]
async fn http_client_is_shared_per_context() {
    let ctx = context(None).await;
    assert!(ctx.shared_store.get::<HttpClient>().is_none());
    let _ = http_client(&ctx);
    let _ = http_client(&ctx);
    assert!(ctx.shared_store.get::<HttpClient>().is_some());
}

#[cfg(feature = "sqlite")]
#[tokio::test]
async fn deliveries_go_through_a_real_queue_as_one_job_per_channel() {
    use crate::bgworker::{sqlt, JobStatus};

    let tree = tree_fs::TreeBuilder::default()
        .drop(true)
        .create()
        .expect("temp dir");
    let queue = sqlt::create_provider(
        &crate::config::SqliteQueueConfig {
            uri: format!(
                "sqlite://{}?mode=rwc",
                tree.root.join("queue.sqlite").display()
            ),
            dangerously_flush: false,
            enable_logging: false,
            max_connections: 1,
            min_connections: 1,
            connect_timeout: 500,
            idle_timeout: 500,
            poll_interval_sec: 1,
            num_workers: 1,
            reaper: None,
            process: crate::config::WorkerProcessConfig::default(),
            retention: None,
            pragmas: BTreeMap::new(),
        },
        std::time::Duration::from_secs(5),
    )
    .await
    .expect("sqlite queue");
    queue.setup().await.expect("queue setup");

    let mut ctx = context(Some(Notifications::default())).await;
    ctx.config.workers.mode = WorkerMode::BackgroundQueue;
    // Registers with the configured retry policy, as boot does.
    register_worker(&ctx, &queue).await.expect("register");
    ctx.queue_provider = Some(Arc::new(queue));

    let book = Book::default();
    book.set(
        "acme",
        Destination::new("https://hooks.slack.invalid/KEYED-SECRET").signed("KEYED-SIGNING"),
    );
    set_destinations(&ctx, book);

    let report = QueuePaused::to(vec![
        Channel::slack_url("https://hooks.slack.invalid/T1"),
        Channel::webhook_url("https://example.invalid/in"),
        Channel::webhook_for("acme"),
    ])
    .deliver_later(&ctx)
    .await;
    assert_eq!(report.accepted, 3);

    let jobs = ctx
        .queue_provider
        .as_ref()
        .unwrap()
        .get_jobs(Some(&vec![JobStatus::Queued]), None)
        .await
        .expect("list jobs");
    assert_eq!(jobs.len(), 3);
    for job in jobs {
        assert_eq!(job.name, "NotificationWorker");
        let stored = job.data.to_string();
        assert!(!stored.contains("KEYED-SECRET"), "{stored}");
        assert!(!stored.contains("KEYED-SIGNING"), "{stored}");
        let delivery: Delivery = serde_json::from_value(job.args()).expect("job is a Delivery");
        assert_eq!(delivery.event, "queue_paused");
    }
}

// -- recording (`notifications.stub: true` / `testing::record`) --

fn stubbed(notifications: Notifications) -> Option<Notifications> {
    Some(Notifications {
        stub: true,
        ..notifications
    })
}

#[tokio::test]
async fn stub_config_records_resolved_deliveries_instead_of_sending() {
    let (base, log) = mock_server(StatusCode::OK).await;
    let ctx = context(stubbed(Notifications {
        slack: Some(SlackNotifications {
            webhook_url: format!("{base}/configured"),
        }),
        ..Notifications::default()
    }))
    .await;
    assert!(testing::is_recording(&ctx));

    let report = QueuePaused::to(vec![Channel::slack(), Channel::webhook()])
        .deliver_later(&ctx)
        .await;

    // The webhook has no config, so it is skipped exactly as when sending.
    assert_eq!(
        report,
        Report {
            accepted: 1,
            skipped: 1,
            failed: 0
        }
    );
    assert!(requests(&log).is_empty(), "nothing is sent while recording");
    let sent = testing::deliveries(&ctx);
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].channel, "slack");
    assert_eq!(sent[0].event, "queue_paused");
    assert_eq!(sent[0].to, [format!("{base}/configured")]);
    assert!(sent[0].text().contains("Queue paused by ana"), "{sent:?}");
}

#[tokio::test]
async fn record_turns_recording_on_without_config_and_captures_webhook_details() {
    let (base, log) = mock_server(StatusCode::OK).await;
    let ctx = context(None).await;
    assert!(!testing::is_recording(&ctx));
    testing::record(&ctx);

    QueuePaused::to(vec![Channel::webhook_url(format!("{base}/hook"))
        .signed("s3cret")
        .header("X-Team", "infra")])
    .deliver_later(&ctx)
    .await;

    assert!(requests(&log).is_empty());
    let sent = testing::deliveries(&ctx);
    assert_eq!(sent.len(), 1);
    let hook = &sent[0];
    assert_eq!(hook.channel, "webhook");
    assert_eq!(hook.to, [format!("{base}/hook")]);
    assert!(hook.signed);
    assert_eq!(
        hook.headers.get("X-Team").map(String::as_str),
        Some("infra")
    );
    assert_eq!(hook.payload["id"], hook.id.as_str());
    assert_eq!(hook.payload["data"]["by"], "ana");
    assert_eq!(hook.text(), "Queue paused by ana\ndeploy freeze");
}

#[tokio::test]
async fn recording_is_synchronous_even_in_background_queue_mode() {
    let mut ctx = context(stubbed(Notifications::default())).await;
    // No queue provider: a real enqueue would fail here.
    ctx.config.workers.mode = WorkerMode::BackgroundQueue;
    assert!(ctx.queue_provider.is_none());

    let report = QueuePaused::to(vec![Channel::slack_url("https://hooks.example.com/x")])
        .deliver_later(&ctx)
        .await;

    assert_eq!(report.accepted, 1);
    assert_eq!(testing::deliveries(&ctx).len(), 1);
}

#[cfg(feature = "mailer")]
#[tokio::test]
async fn recorded_email_has_resolved_recipients_and_needs_no_mailer() {
    let mut ctx = context(stubbed(Notifications {
        email: Some(crate::config::EmailNotifications {
            to: vec!["ops@example.com".to_string()],
            from: Some("Alerts <alerts@example.com>".to_string()),
        }),
        ..Notifications::default()
    }))
    .await;
    ctx.mailer = crate::mailer::EmailSender::unconfigured();

    let report = QueuePaused::to(vec![Channel::email()])
        .deliver_now(&ctx)
        .await
        .unwrap();

    assert_eq!(report.accepted, 1);
    let sent = testing::deliveries(&ctx);
    assert_eq!(sent[0].channel, "email");
    assert_eq!(sent[0].to, ["ops@example.com"]);
    assert_eq!(sent[0].payload["from"], "Alerts <alerts@example.com>");
    assert!(
        sent[0].text().starts_with("Queue paused by ana\n"),
        "{sent:?}"
    );
}

#[tokio::test]
async fn a_recorded_delivery_without_a_destination_still_fails() {
    let ctx = context(stubbed(Notifications::default())).await;

    // An explicit webhook with an unconfigured default: rendering succeeds
    // but resolution fails, as it would in the worker.
    let delivery = Delivery {
        id: "1".to_string(),
        event: "e".to_string(),
        target: Target::Webhook {
            url: None,
            secret: None,
            headers: BTreeMap::new(),
            payload: json!({}),
        },
    };
    let recorder = testing::recorder(&ctx).unwrap();
    assert!(recorder.record(&ctx, delivery).await.is_err());
    assert!(testing::deliveries(&ctx).is_empty());
}

#[tokio::test]
async fn clear_forgets_deliveries_and_contexts_do_not_share_recordings() {
    let one = context(stubbed(Notifications::default())).await;
    let two = context(stubbed(Notifications::default())).await;
    let notifier = QueuePaused::to(vec![Channel::slack_url("https://hooks.example.com/x")]);

    notifier.deliver_later(&one).await;
    notifier.deliver_later(&one).await;
    notifier.deliver_later(&two).await;

    assert_eq!(testing::deliveries(&one).len(), 2);
    assert_eq!(testing::deliveries(&two).len(), 1);
    testing::clear(&one);
    assert!(testing::deliveries(&one).is_empty());
    assert!(testing::is_recording(&one));
    assert_eq!(testing::deliveries(&two).len(), 1);
}

#[tokio::test]
async fn foreground_blocking_mode_sends_before_deliver_later_returns() {
    let (base, log) = mock_server(StatusCode::OK).await;
    let ctx = context(None).await;
    assert_eq!(ctx.config.workers.mode, WorkerMode::ForegroundBlocking);

    QueuePaused::to(vec![Channel::slack_url(format!("{base}/now"))])
        .deliver_later(&ctx)
        .await;

    // No waiting, no polling: the request already happened.
    assert_eq!(requests(&log).len(), 1);
}

// -- keyed destinations (`slack_for` / `webhook_for`) --

/// Destinations kept in memory, changeable between enqueue and run like rows
/// in an app's database. The key `down` fails as a broken database would.
#[derive(Clone, Default)]
struct Book(Arc<Mutex<BTreeMap<String, Destination>>>);

impl Book {
    fn set(&self, key: &str, destination: Destination) {
        self.0.lock().unwrap().insert(key.to_string(), destination);
    }

    fn remove(&self, key: &str) {
        self.0.lock().unwrap().remove(key);
    }
}

#[async_trait]
impl Destinations for Book {
    async fn resolve(
        &self,
        _ctx: &AppContext,
        channel: &str,
        key: &str,
    ) -> Result<Option<Destination>> {
        assert!(channel == "slack" || channel == "webhook", "{channel}");
        if key == "down" {
            return Err(Error::string("database unavailable"));
        }
        Ok(self.0.lock().unwrap().get(key).cloned())
    }
}

fn keyed_delivery(ctx: &AppContext, channel: Channel) -> Delivery {
    let (mut deliveries, skipped) = QueuePaused::to(vec![channel])
        .deliveries(ctx)
        .expect("renders");
    assert_eq!(skipped, 0);
    deliveries.remove(0)
}

#[tokio::test]
async fn keyed_channels_queue_only_the_key_and_resolve_when_the_job_runs() {
    let (base, log) = mock_server(StatusCode::OK).await;
    let ctx = context(None).await;
    let book = Book::default();
    book.set("acme", Destination::new(format!("{base}/old-SLACKSECRET")));
    set_destinations(&ctx, book.clone());

    let delivery = keyed_delivery(&ctx, Channel::slack_for("acme"));
    let stored = serde_json::to_string(&delivery).unwrap();
    assert!(!stored.contains("SLACKSECRET"), "{stored}");
    assert!(stored.contains(r#""key":"acme""#), "{stored}");

    // Rotated after enqueue, before the job runs: the job uses the new URL.
    book.set("acme", Destination::new(format!("{base}/rotated")));
    let delivery: Delivery = serde_json::from_str(&stored).unwrap();
    NotificationWorker::perform(&ctx, Json(delivery))
        .await
        .expect("sent");

    let sent = requests(&log);
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].path, "/rotated");
    assert!(sent[0].json()["text"]
        .as_str()
        .unwrap()
        .contains("Queue paused by ana"));
}

#[tokio::test]
async fn keyed_destinations_looked_up_at_run_time_are_still_guarded() {
    let (base, log) = mock_server(StatusCode::OK).await;
    let port = base.rsplit(':').next().unwrap();
    let ctx = guarded_context().await;
    let book = Book::default();
    // Per-record URLs come from app data, so they are the ones most likely
    // to point somewhere they should not.
    book.set("ip", Destination::new(format!("{base}/ip")));
    book.set(
        "name",
        Destination::new(format!("http://localhost:{port}/name")),
    );
    set_destinations(&ctx, book.clone());

    for channel in [
        Channel::slack_for("ip"),
        Channel::webhook_for("ip"),
        Channel::webhook_for("name"),
    ] {
        // Recorded as a refusal, not as a delivery.
        assert_eq!(
            NotificationWorker::send(&ctx, keyed_delivery(&ctx, channel.clone()))
                .await
                .unwrap(),
            Outcome::Refused
        );
        NotificationWorker::perform(&ctx, Json(keyed_delivery(&ctx, channel)))
            .await
            .expect("a refusal is dropped, not retried");
    }

    assert!(requests(&log).is_empty(), "{:?}", requests(&log));
}

#[tokio::test]
async fn keyed_webhook_is_signed_with_the_resolved_secret_and_channel_headers_win() {
    let (base, log) = mock_server(StatusCode::OK).await;
    let ctx = context(None).await;
    let book = Book::default();
    book.set(
        "acme",
        Destination::new(format!("{base}/in"))
            .signed("ROTATING-SECRET")
            .header("Authorization", "Bearer HEADERSECRET")
            .header("X-Team", "from-book"),
    );
    set_destinations(&ctx, book);

    let delivery = keyed_delivery(
        &ctx,
        Channel::webhook_for("acme").header("X-Team", "from-channel"),
    );
    let stored = serde_json::to_string(&delivery).unwrap();
    for secret in ["ROTATING-SECRET", "HEADERSECRET", "127.0.0.1"] {
        assert!(!stored.contains(secret), "{secret} queued: {stored}");
    }

    NotificationWorker::perform(&ctx, Json(delivery))
        .await
        .expect("sent");
    let req = &requests(&log)[0];
    assert_eq!(req.path, "/in");
    assert_eq!(
        req.header("authorization").as_deref(),
        Some("Bearer HEADERSECRET")
    );
    assert_eq!(req.header("x-team").as_deref(), Some("from-channel"));
    assert_eq!(req.json()["event"], "queue_paused");
    assert!(webhook::verify_signature(
        "ROTATING-SECRET",
        &req.header("x-loco-timestamp").unwrap(),
        &req.body,
        &req.header("x-loco-signature").unwrap()
    ));
}

#[tokio::test]
async fn keyed_channels_without_registered_destinations_are_skipped() {
    let ctx = context(None).await;
    let report = QueuePaused::to(vec![
        Channel::slack_for("acme"),
        Channel::webhook_for("acme"),
    ])
    .deliver_later(&ctx)
    .await;
    assert_eq!(report.skipped, 2);
    assert_eq!(report.accepted, 0);

    set_destinations(&ctx, Book::default());
    let report = QueuePaused::to(vec![Channel::slack_for(" ")])
        .deliver_later(&ctx)
        .await;
    assert_eq!(report.skipped, 1, "an empty key has nowhere to go");
}

#[tokio::test]
async fn a_destination_gone_by_run_time_is_dropped_and_a_lookup_failure_retries() {
    let (base, log) = mock_server(StatusCode::OK).await;
    let ctx = context(None).await;
    let book = Book::default();
    book.set("acme", Destination::new(format!("{base}/s")));
    book.set("blank", Destination::new("  "));
    set_destinations(&ctx, book.clone());

    let delivery = keyed_delivery(&ctx, Channel::slack_for("acme"));
    book.remove("acme");
    NotificationWorker::perform(&ctx, Json(delivery))
        .await
        .expect("a deleted destination completes the job");

    NotificationWorker::perform(
        &ctx,
        Json(keyed_delivery(&ctx, Channel::webhook_for("blank"))),
    )
    .await
    .expect("an empty URL counts as gone");
    assert!(requests(&log).is_empty());

    let err =
        NotificationWorker::perform(&ctx, Json(keyed_delivery(&ctx, Channel::slack_for("down"))))
            .await
            .expect_err("a failing lookup fails the job so the queue retries");
    assert!(err.to_string().contains("database unavailable"), "{err}");
}

#[tokio::test]
async fn recorded_keyed_deliveries_show_the_resolved_destination() {
    let ctx = context(stubbed(Notifications::default())).await;
    let book = Book::default();
    book.set(
        "acme",
        Destination::new("https://hooks.example.com/acme").signed("s"),
    );
    set_destinations(&ctx, book);

    let report = QueuePaused::to(vec![
        Channel::webhook_for("acme"),
        Channel::slack_for("missing"),
    ])
    .deliver_later(&ctx)
    .await;
    assert_eq!(report.accepted, 1);
    assert_eq!(report.skipped, 1, "a missing key is not reported as sent");

    let sent = testing::deliveries(&ctx);
    assert_eq!(
        sent.len(),
        1,
        "the missing destination is dropped: {sent:?}"
    );
    assert_eq!(sent[0].channel, "webhook");
    assert_eq!(
        sent[0].to,
        vec!["https://hooks.example.com/acme".to_string()]
    );
    assert!(sent[0].signed);
}

#[test]
fn jobs_queued_before_keyed_channels_still_deserialize() {
    let old = json!({
        "id": "d1",
        "event": "queue_paused",
        "target": {
            "channel": "webhook",
            "url": null,
            "secret": null,
            "payload": {"title": "t"}
        }
    });
    let delivery: Delivery = serde_json::from_value(old).expect("old shape");
    assert!(matches!(delivery.target, Target::Webhook { url: None, .. }));
}

#[test]
fn keyed_debug_output_hides_resolved_secrets() {
    let destination = Destination::new("https://hooks.slack.test/SLACKSECRET")
        .signed("WEBHOOKSECRET")
        .header("Authorization", "HEADERSECRET");
    let channel = Channel::webhook_for("acme").header("Authorization", "HEADERSECRET");
    let dump = format!("{destination:?} {channel:?}");
    for secret in ["WEBHOOKSECRET", "HEADERSECRET", "SLACKSECRET"] {
        assert!(!dump.contains(secret), "{secret} leaked: {dump}");
    }
}

#[tokio::test]
async fn keyed_deliver_now_reports_sent_gone_and_lookup_failures() {
    let (base, log) = mock_server(StatusCode::OK).await;
    let ctx = context(None).await;
    let book = Book::default();
    book.set("acme", Destination::new(format!("{base}/acme")));
    set_destinations(&ctx, book);

    let report = QueuePaused::to(vec![
        Channel::slack_for("acme"),
        Channel::webhook_for("missing"),
    ])
    .deliver_now(&ctx)
    .await
    .expect("a gone destination is not an error");
    assert_eq!(report.accepted, 1);
    assert_eq!(report.skipped, 1);
    assert_eq!(report.failed, 0);
    let sent = requests(&log);
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].path, "/acme");

    let err = QueuePaused::to(vec![Channel::slack_for("acme"), Channel::slack_for("down")])
        .deliver_now(&ctx)
        .await
        .expect_err("a failing lookup is returned");
    assert!(err.to_string().contains("database unavailable"), "{err}");
    assert_eq!(requests(&log).len(), 2, "the other channel was still sent");
}

#[tokio::test]
async fn keyed_deliver_later_in_foreground_blocking_mode_counts_each_outcome() {
    let (base, log) = mock_server(StatusCode::OK).await;
    let ctx = context(None).await;
    assert_eq!(ctx.config.workers.mode, WorkerMode::ForegroundBlocking);
    let book = Book::default();
    book.set("acme", Destination::new(format!("{base}/acme")));
    set_destinations(&ctx, book);

    let report = QueuePaused::to(vec![
        Channel::webhook_for("acme"),
        Channel::slack_for("missing"),
        Channel::slack_for("down"),
    ])
    .deliver_later(&ctx)
    .await;
    assert_eq!(
        report,
        Report {
            accepted: 1,
            skipped: 1,
            failed: 1,
        }
    );
    let sent = requests(&log);
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].path, "/acme");
}

#[tokio::test]
async fn channel_headers_replace_looked_up_ones_in_any_letter_case() {
    let (base, log) = mock_server(StatusCode::OK).await;
    let ctx = context(Some(Notifications {
        webhook: Some(WebhookNotifications {
            url: format!("{base}/default"),
            secret: None,
            headers: BTreeMap::from([("Authorization".to_string(), "Bearer CONFIG".to_string())]),
        }),
        ..Notifications::default()
    }))
    .await;
    let book = Book::default();
    book.set(
        "acme",
        Destination::new(format!("{base}/keyed")).header("Authorization", "Bearer BOOK"),
    );
    set_destinations(&ctx, book);

    QueuePaused::to(vec![
        Channel::webhook_for("acme").header("authorization", "Bearer CHANNEL"),
        Channel::webhook().header("AUTHORIZATION", "Bearer CHANNEL"),
    ])
    .deliver_now(&ctx)
    .await
    .expect("sent");

    let sent = requests(&log);
    assert_eq!(sent.len(), 2);
    for req in sent {
        let values: Vec<_> = req
            .headers
            .get_all("authorization")
            .iter()
            .map(|v| v.to_str().unwrap().to_string())
            .collect();
        assert_eq!(values, vec!["Bearer CHANNEL".to_string()], "{}", req.path);
    }
}
