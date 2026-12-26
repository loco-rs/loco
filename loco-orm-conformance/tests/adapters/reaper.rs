//! `reaper_test.rb` (unit XD, D2312): Rails' `ConnectionPool::Reaper`, the background task that looks after
//! every pool registered at one frequency. `FakePool` is Rails' own stand-in, a `Maintainable`; the pools of the
//! other rows are real (`Db::connection_pool()`), and a thread that dies holding a connection is a task that
//! `abandon`s it.
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use loco_orm::connection_pool::{BoxFuture, Maintainable, PoolHandle, Reaper};
use loco_orm::pool_settings::PoolSettings;
use loco_orm::{ConnectOptions, Db};
use loco_orm_conformance::oracle::{check, check_held, rails_skipped, Dialect};
use loco_orm_conformance::prelude::*;

#[derive(Default)]
struct FakePool {
    reaped: AtomicBool,
    flushed: AtomicBool,
    discarded: AtomicBool,
}

impl FakePool {
    fn new(discarded: bool) -> Arc<Self> {
        Arc::new(Self {
            discarded: AtomicBool::new(discarded),
            ..Self::default()
        })
    }

    fn reaped(&self) -> bool {
        self.reaped.load(Ordering::SeqCst)
    }

    fn flushed(&self) -> bool {
        self.flushed.load(Ordering::SeqCst)
    }

    fn discard(&self) {
        self.discarded.store(true, Ordering::SeqCst);
    }
}

fn done() -> BoxFuture<'static> {
    Box::pin(async {})
}

impl Maintainable for FakePool {
    fn reap(&self) -> BoxFuture<'_> {
        self.reaped.store(true, Ordering::SeqCst);
        done()
    }
    fn flush(&self) -> BoxFuture<'_> {
        self.flushed.store(true, Ordering::SeqCst);
        done()
    }
    fn prepopulate(&self) -> BoxFuture<'_> {
        done()
    }
    fn retire_old_connections(&self) -> BoxFuture<'_> {
        done()
    }
    fn keep_alive(&self) -> BoxFuture<'_> {
        done()
    }
    fn preconnect(&self) -> BoxFuture<'_> {
        done()
    }
    fn discarded(&self) -> bool {
        self.discarded.load(Ordering::SeqCst)
    }
    fn maintainable(&self) -> bool {
        !self.discarded() && !self.flushed() && !self.reaped()
    }
}

/// `Thread.pass until ..`
async fn pass_until(mut done: impl FnMut() -> bool) {
    for _ in 0..5000 {
        if done() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(1)).await;
    }
    panic!("the reaper never got there");
}

fn url(tag: &str) -> String {
    match Dialect::current() {
        Dialect::Sqlite => {
            let dir =
                std::env::temp_dir().join(format!("loco_reaper_{}_{tag}", std::process::id()));
            std::fs::create_dir_all(&dir).unwrap();
            format!("sqlite://{}?mode=rwc", dir.join("db.sqlite3").display())
        }
        Dialect::Postgres => std::env::var("ORM_PG_URL").expect("ORM_PG_URL"),
    }
}

/// `duplicated_pool_config(reaping_frequency: ..)` and `ConnectionPool.new`.
async fn new_pool(tag: &str, frequency: Option<&str>) -> Db {
    let mut pairs = vec![("checkout_timeout", Some("0.2"))];
    if let Some(f) = frequency {
        pairs.push(("reaping_frequency", Some(f)));
    }
    let settings = PoolSettings::from_pairs(&pairs).unwrap();
    Db::connect_with(settings.apply(ConnectOptions::new(url(tag)).lazy_pool(true)))
        .await
        .unwrap()
}

/// `new_conn_in_thread(pool)`: a task checks a connection out, connects it and stops holding it; `die` ends it.
async fn new_conn_in_task(
    pool: &PoolHandle,
) -> (u64, Arc<AtomicBool>, tokio::task::JoinHandle<()>) {
    let (ready, die) = (
        Arc::new(AtomicBool::new(false)),
        Arc::new(AtomicBool::new(false)),
    );
    let (p, r, d) = (pool.clone(), Arc::clone(&ready), Arc::clone(&die));
    let id = Arc::new(std::sync::atomic::AtomicU64::new(0));
    let i = Arc::clone(&id);
    let task = tokio::spawn(async move {
        let mut conn = p.checkout().await.unwrap();
        conn.connect().await.unwrap(); // ensure connected
        i.store(conn.id(), Ordering::SeqCst);
        r.store(true, Ordering::SeqCst);
        pass_until(|| d.load(Ordering::SeqCst)).await;
        // The thread is terminated holding the connection.
        conn.abandon();
    });
    pass_until(|| ready.load(Ordering::SeqCst)).await;
    (id.load(Ordering::SeqCst), die, task)
}

fn in_use(pool: &PoolHandle, id: u64) -> bool {
    pool.connections().iter().any(|c| c.id == id && c.in_use)
}

#[tokio::test]
async fn reaper__test_nil_time() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let fp = FakePool::new(false);
    check_held("L57", &["refute"], !fp.reaped());
    // A reaper with no time never reaps.
    Reaper::new(fp.clone(), None).run();
    tokio::time::sleep(Duration::from_millis(20)).await;
    check_held("L60", &["refute"], !fp.reaped());
    fp.discard();
}

#[tokio::test]
async fn reaper__test_some_time() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let fp = FakePool::new(false);
    check_held("L67", &["refute"], !fp.reaped());
    Reaper::new(fp.clone(), Some(0.0001)).run();
    pass_until(|| fp.flushed()).await;
    check_held("L74", &["assert"], fp.reaped());
    check_held("L75", &["assert"], fp.flushed());
    fp.discard();
}

#[tokio::test]
async fn reaper__test_pool_has_reaper() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let db = new_pool("has", None).await;
    let pool = db.connection_pool();
    check_held("L85", &["assert"], pool.reaper_frequency().is_some());
    pool.discard().await;
}

#[tokio::test]
async fn reaper__test_reaping_frequency_configuration() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let db = new_pool("freq", Some("10.01")).await;
    let pool = db.connection_pool();
    check("L94", &pool.reaper_frequency().unwrap());
    pool.discard().await;
}

#[tokio::test]
async fn reaper__test_connection_pool_starts_reaper() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let db = new_pool("starts", Some("0.0001")).await;
    let pool = db.connection_pool();
    let (id, die, child) = new_conn_in_task(&pool).await;
    check_held("L105", &["assert_predicate"], in_use(&pool, id));
    die.store(true, Ordering::SeqCst);
    child.await.unwrap();
    pass_until(|| !in_use(&pool, id)).await;
    check_held("L110", &["refute_predicate"], !in_use(&pool, id));
    pool.discard().await;
}

#[tokio::test]
async fn reaper__test_reaper_works_after_pool_discard() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    for round in 0..2 {
        let db = new_pool(&format!("again{round}"), Some("0.0001")).await;
        let pool = db.connection_pool();
        let (id, die, child) = new_conn_in_task(&pool).await;
        check_held("L123", &["assert_predicate"], in_use(&pool, id));
        die.store(true, Ordering::SeqCst);
        child.await.unwrap();
        pass_until(|| !in_use(&pool, id)).await;
        check_held("L128", &["refute_predicate"], !in_use(&pool, id));
        pool.discard().await;
    }
}

#[tokio::test]
async fn reaper__test_reap_flush_on_discarded_pool() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let db = new_pool("discarded", None).await;
    let pool = db.connection_pool();
    pool.discard().await;
    // `pool.reap; pool.flush`: neither finds a slot in a discarded pool.
    pool.reap();
    let idle = PoolSettings::from_pairs(&[]).unwrap().idle_timeout;
    let closed = pool.flush(idle.map(|t| t.as_secs_f64())).await;
    check_held(
        "L141",
        &["assert_nothing_raised"],
        closed == 0 && pool.connections().is_empty(),
    );
}

#[tokio::test]
async fn reaper__test_reaper_does_not_reap_discarded_connection_pools() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let discarded_pool = FakePool::new(true);
    let pool = FakePool::new(false);
    Reaper::new(discarded_pool.clone(), Some(0.001)).run();
    Reaper::new(pool.clone(), Some(0.001)).run();
    pass_until(|| pool.flushed()).await;
    check_held("L199", &["refute"], !discarded_pool.reaped());
    check_held("L200", &["assert"], pool.reaped());
    pool.discard();
}

#[tokio::test]
async fn reaper__test_discard_pool_removes_pool_from_registry() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let db = new_pool("registry", Some("0.1")).await;
    let pool = db.connection_pool();
    let maintained = pool.maintainable();
    check_held("L209", &["assert"], Reaper::registered(&maintained));
    pool.discard().await;
    check_held("L215", &["assert"], !Reaper::registered(&maintained));
}

#[tokio::test]
async fn reaper__test_discard_pool_kills_reaper_thread_when_no_pools_remain() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let db = new_pool("kills", Some("100")).await;
    let pool = db.connection_pool();
    let thread = Reaper::thread(100.0);
    check_held(
        "L225",
        &["assert"],
        thread
            .as_ref()
            .is_some_and(loco_orm::connection_pool::ReaperThread::alive),
    );
    pool.discard().await;
    check_held(
        "L229",
        &["refute"],
        !thread
            .as_ref()
            .is_some_and(loco_orm::connection_pool::ReaperThread::alive),
    );
}

#[tokio::test]
async fn reaper__test_discard_pool_does_not_kill_thread_when_other_pools_remain() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let db1 = new_pool("keeps1", Some("100")).await;
    let db2 = new_pool("keeps2", Some("100")).await;
    let (pool1, pool2) = (db1.connection_pool(), db2.connection_pool());
    let thread = Reaper::thread(100.0);
    check_held(
        "L238",
        &["assert"],
        thread
            .as_ref()
            .is_some_and(loco_orm::connection_pool::ReaperThread::alive),
    );
    pool1.discard().await;
    check_held(
        "L242",
        &["assert"],
        thread
            .as_ref()
            .is_some_and(loco_orm::connection_pool::ReaperThread::alive),
    );
    pool2.discard().await;
}
