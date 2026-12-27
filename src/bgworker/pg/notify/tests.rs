//! Two queue handles on one database stand for two processes.

use std::{
    collections::HashMap,
    sync::{atomic::Ordering, Arc},
    time::{Duration, Instant},
};

use serde_json::json;
use tokio::{sync::mpsc, task::JoinHandle, time::timeout};

use super::*;
use crate::{
    bgworker::{JobHandler, Queue},
    tests_cfg::postgres::setup_postgres_database,
};

const PATIENCE: Duration = Duration::from_secs(20);

/// An app's queue whose workers look at it once an hour.
async fn queue(uri: &str, more: serde_json::Value) -> Arc<Queue> {
    let mut config = json!({ "uri": uri, "num_workers": 1, "poll_interval_sec": 3600 });
    config
        .as_object_mut()
        .unwrap()
        .extend(more.as_object().unwrap().clone());
    Arc::new(
        super::super::create_provider(&serde_json::from_value(config).unwrap(), PATIENCE)
            .await
            .unwrap(),
    )
}

/// Runs workers which send the number of each job.
async fn work(
    queue: &Arc<Queue>,
    tags: &[&str],
    ran: &mpsc::UnboundedSender<u64>,
) -> JoinHandle<()> {
    let ran = ran.clone();
    let handler: JobHandler = Box::new(move |_id, data| {
        let ran = ran.clone();
        Box::pin(async move {
            ran.send(data["n"].as_u64().unwrap()).unwrap();
            Ok(())
        })
    });
    queue
        .0
        .register_handler("Count".into(), handler)
        .await
        .unwrap();
    let (queue, tags) = (
        queue.clone(),
        tags.iter().map(ToString::to_string).collect(),
    );
    tokio::spawn(async move { queue.run(tags).await.unwrap() })
}

async fn add(queue: &Queue, n: u64) {
    queue
        .enqueue("Count".into(), None, json!({ "n": n }), None, None)
        .await
        .unwrap();
}

async fn next(ran: &mut mpsc::UnboundedReceiver<u64>) -> u64 {
    timeout(PATIENCE, ran.recv())
        .await
        .expect("a job in time")
        .unwrap()
}

/// The server's processes for listening connections to this database.
async fn listeners(pool: &PgPool) -> Vec<i32> {
    sqlx::query_scalar(
        "SELECT pid FROM pg_stat_activity WHERE datname = current_database() \
         AND query LIKE 'LISTEN%'",
    )
    .fetch_all(pool)
    .await
    .unwrap()
}

/// Waits until `count` connections listen.
async fn until_listeners(pool: &PgPool, count: usize) -> Vec<i32> {
    let started = Instant::now();
    loop {
        let pids = listeners(pool).await;
        if pids.len() == count {
            return pids;
        }
        assert!(started.elapsed() < PATIENCE, "{count} listeners in time");
        sleep(Duration::from_millis(20)).await;
    }
}

#[tokio::test]
async fn a_job_of_another_process_starts_without_waiting_for_the_poll() {
    let (uri, _server) = setup_postgres_database().await;
    let (web, worker) = (queue(&uri, json!({})).await, queue(&uri, json!({})).await);
    web.setup().await.unwrap();
    let pool = PgPool::connect(&uri).await.unwrap();
    let (sent, mut ran) = mpsc::unbounded_channel();
    let running = work(&worker, &[], &sent).await;
    until_listeners(&pool, 1).await;
    for n in 0..3 {
        add(&web, n).await;
        assert_eq!(next(&mut ran).await, n);
    }

    // A new connection takes the place of a lost one, and what was queued in between is found.
    let lost = listeners(&pool).await[0];
    sqlx::query("SELECT pg_terminate_backend($1)")
        .bind(lost)
        .execute(&pool)
        .await
        .unwrap();
    add(&web, 3).await;
    assert_eq!(next(&mut ran).await, 3);
    assert_ne!(until_listeners(&pool, 1).await[0], lost);

    // The connection closes with the workers.
    worker.shutdown().unwrap();
    timeout(PATIENCE, running).await.unwrap().unwrap();
    until_listeners(&pool, 0).await;
}

#[tokio::test]
async fn the_poll_finds_a_job_whose_notice_is_lost() {
    let (uri, _server) = setup_postgres_database().await;
    let quiet = json!({ "enable_listen_notify": false, "poll_interval_sec": 1 });
    let (web, worker) = (
        queue(&uri, quiet).await,
        queue(&uri, json!({ "poll_interval_sec": 1 })).await,
    );
    web.setup().await.unwrap();
    let pool = PgPool::connect(&uri).await.unwrap();
    let (sent, mut ran) = mpsc::unbounded_channel();
    let running = work(&worker, &[], &sent).await;
    until_listeners(&pool, 1).await;
    add(&web, 7).await;
    assert_eq!(next(&mut ran).await, 7);
    worker.shutdown().unwrap();
    timeout(PATIENCE, running).await.unwrap().unwrap();
}

#[tokio::test]
async fn turned_off_it_takes_no_connection() {
    let (uri, _server) = setup_postgres_database().await;
    let worker = queue(
        &uri,
        json!({ "enable_listen_notify": false, "poll_interval_sec": 1 }),
    )
    .await;
    worker.setup().await.unwrap();
    let pool = PgPool::connect(&uri).await.unwrap();
    let (sent, mut ran) = mpsc::unbounded_channel();
    let running = work(&worker, &[], &sent).await;
    add(&worker, 1).await;
    next(&mut ran).await;
    sleep(Duration::from_millis(500)).await;
    assert_eq!(listeners(&pool).await, Vec::<i32>::new());
    worker.shutdown().unwrap();
    timeout(PATIENCE, running).await.unwrap().unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn many_workers_in_two_processes_run_each_job_once() {
    const JOBS: u64 = 2000;
    let (uri, _server) = setup_postgres_database().await;
    let eight = json!({ "num_workers": 8 });
    let web = queue(&uri, json!({})).await;
    web.setup().await.unwrap();
    let (sent, mut ran) = mpsc::unbounded_channel();
    let mut running = Vec::new();
    for _ in 0..2 {
        let worker = queue(&uri, eight.clone()).await;
        running.push((work(&worker, &[], &sent).await, worker));
    }
    until_listeners(&PgPool::connect(&uri).await.unwrap(), 2).await;
    for n in 0..JOBS {
        add(&web, n).await;
    }
    let mut times = HashMap::new();
    for _ in 0..JOBS {
        *times.entry(next(&mut ran).await).or_insert(0) += 1;
    }
    for (running, worker) in running {
        worker.shutdown().unwrap();
        timeout(PATIENCE, running).await.unwrap().unwrap();
    }
    assert!(ran.try_recv().is_err(), "a job ran twice");
    assert_eq!(times.len() as u64, JOBS);
}

#[tokio::test]
async fn workers_are_not_roused_for_jobs_they_do_not_take() {
    let (uri, _server) = setup_postgres_database().await;
    let web = queue(&uri, json!({})).await;
    web.setup().await.unwrap();
    let pool = PgPool::connect(&uri).await.unwrap();
    let token = CancellationToken::new();
    let mut wakes = Vec::new();
    for tags in [vec![], vec!["mail".to_string()], vec!["report".to_string()]] {
        let wake = Wake::default();
        let notices = Notices::new(pool.clone());
        tokio::spawn(notices.listen(tags, 1, wake.clone(), token.clone()));
        // Once they arrive, workers look for what they have missed.
        timeout(PATIENCE, wake.queued()).await.unwrap();
        wakes.push(wake);
    }
    let roused = async || {
        let mut roused = Vec::new();
        for wake in &wakes {
            roused.push(
                timeout(Duration::from_millis(500), wake.queued())
                    .await
                    .is_ok(),
            );
        }
        roused
    };
    let add = async |tags: Option<Vec<String>>| {
        web.enqueue("Count".into(), None, json!({ "n": 1 }), tags, None)
            .await
            .unwrap();
    };
    add(None).await;
    assert_eq!(roused().await, [true, false, false]);
    add(Some(vec!["mail".into()])).await;
    assert_eq!(roused().await, [false, true, false]);
    add(Some(vec!["mail".into(), "report".into()])).await;
    assert_eq!(roused().await, [false, true, true]);
    token.cancel();
}

/// As behind a pooler that gives each transaction another connection.
#[tokio::test]
async fn a_server_that_passes_on_no_notices_is_found_out() {
    let (uri, _server) = setup_postgres_database().await;
    let web = queue(&uri, json!({})).await;
    web.setup().await.unwrap();
    let heard = PgPool::connect(&uri).await.unwrap();
    // What is sent in another database reaches no listener here.
    let (elsewhere, _server) = setup_postgres_database().await;
    queue(&elsewhere, json!({})).await.setup().await.unwrap();
    let sent_to = PgPool::connect(&elsewhere).await.unwrap();
    let worked = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let works = {
        let worked = worked.clone();
        move || worked.store(true, Ordering::Relaxed)
    };
    let reason = timeout(
        PATIENCE,
        Notices::new(sent_to).hear(&heard, &[], &Wake::default(), works),
    )
    .await
    .unwrap();
    assert_eq!(reason, "our own notice did not arrive");
    assert!(!worked.load(Ordering::Relaxed));
}

#[test]
fn a_notice_with_too_many_tags_is_for_everybody() {
    let mut notice = Notice::default();
    notice.add(2, None);
    notice.add(1, Some(&["mail".into(), "report".into()]));
    let read = |notice: &Notice| {
        let payload = notice.payload().unwrap();
        assert!(payload.len() <= LONGEST);
        serde_json::from_str::<Notice>(&payload).unwrap()
    };
    let few = read(&notice);
    assert_eq!(few.jobs_for(&[]), 2);
    assert_eq!(few.jobs_for(&["mail".into(), "other".into()]), 1);
    assert_eq!(few.jobs_for(&["other".into()]), 0);
    for n in 0..1000 {
        notice.add(1, Some(&[format!("tag-number-{n}")]));
    }
    assert!(read(&notice).jobs_for(&["other".into()]) > 0);
}

/// Forty workers have the ten connections of the default, and all run a job at the same time.
#[tokio::test]
async fn more_workers_than_connections() {
    const WORKERS: usize = 40;
    let (uri, _server) = setup_postgres_database().await;
    let worker = queue(
        &uri,
        json!({ "num_workers": WORKERS, "poll_interval_sec": 1 }),
    )
    .await;
    worker.setup().await.unwrap();
    let one = sqlx::postgres::PgPoolOptions::new().max_connections(1);
    let pool = one.connect(&uri).await.unwrap();

    let together = Arc::new(tokio::sync::Barrier::new(WORKERS));
    let handler: JobHandler = Box::new(move |_id, _data| {
        let together = together.clone();
        Box::pin(async move {
            timeout(PATIENCE, together.wait()).await.unwrap();
            Ok(())
        })
    });
    (worker.0)
        .register_handler("Meet".into(), handler)
        .await
        .unwrap();
    let running = {
        let worker = worker.clone();
        tokio::spawn(async move { worker.run(Vec::new()).await.unwrap() })
    };
    let jobs = vec![(json!({}), None); WORKERS * 10];
    let queued = worker.enqueue_batch("Meet".into(), None, jobs, None).await;
    assert_eq!(queued.unwrap().len(), WORKERS * 10);

    let count = |sql: &'static str| sqlx::query_scalar::<_, i64>(sql).fetch_one(&pool);
    let started = Instant::now();
    let mut most = 0;
    while count("SELECT count(*) FROM pg_loco_queue WHERE status <> 'completed'")
        .await
        .unwrap()
        > 0
    {
        most = most.max(
            count(
                "SELECT count(*) FROM pg_stat_activity WHERE datname = current_database() \
                 AND pid <> pg_backend_pid()",
            )
            .await
            .unwrap(),
        );
        assert!(started.elapsed() < PATIENCE, "every job completes in time");
        sleep(Duration::from_millis(5)).await;
    }
    // One more listens, and one is for the heartbeat.
    assert!(most <= 12, "{most} connections");
    worker.shutdown().unwrap();
    timeout(PATIENCE, running).await.unwrap().unwrap();
}
