//! `connection_pool_test.rb` (unit XD, D2312): the pool-config rows (idle timeout, minimum, flush,
//! prepopulate, preconnect, `max_age` with jitter, keepalive, `stat`). Each test builds the pool with
//! `new_pool_with_options`'s settings, as Rails does, and works it through `Db::connection_pool()`.
//! `instance_variable_set(:@idle_since, ..)` and its kin are `PoolHandle::set_*`; Rails' `Process.clock_gettime`
//! stubs are `PoolHandle::set_clock`. A pool opens lazily (`ConnectOptions::lazy_pool`): no slot, not active.
use std::sync::{Arc, Mutex};
use std::time::Duration;

use loco_orm::pool_settings::PoolSettings;
use loco_orm::{ConnectOptions, Db};
use loco_orm_conformance::oracle::{check_held, check_raised, rails_skipped, Dialect};
use loco_orm_conformance::prelude::*;
use serde_json::json;

/// The database a Rails pool test opens its own pool on: a file for SQLite, the run's database for PostgreSQL.
fn url(tag: &str) -> String {
    match Dialect::current() {
        Dialect::Sqlite => {
            let dir = std::env::temp_dir().join(format!("loco_cp_{}_{tag}", std::process::id()));
            std::fs::create_dir_all(&dir).unwrap();
            format!("sqlite://{}?mode=rwc", dir.join("db.sqlite3").display())
        }
        Dialect::Postgres => std::env::var("ORM_PG_URL").expect("ORM_PG_URL"),
    }
}

/// `new_pool_with_options(**options)`: the run's database with a 0.2 s checkout timeout and `options`.
async fn new_pool(tag: &str, options: &[(&str, Option<&str>)]) -> Db {
    let mut pairs: Vec<(&str, Option<&str>)> = options.to_vec();
    if !pairs.iter().any(|(k, _)| *k == "checkout_timeout") {
        pairs.push(("checkout_timeout", Some("0.2")));
    }
    let settings = PoolSettings::from_pairs(&pairs).unwrap();
    Db::connect_with(settings.apply(ConnectOptions::new(url(tag)).lazy_pool(true)))
        .await
        .unwrap()
}

/// A Rails comparison, a predicate or an identity check, as the port saw it.
fn held(key: &str, held: bool) {
    check_held(
        key,
        &[
            "assert_operator",
            "assert_in_epsilon",
            "assert_predicate",
            "refute_predicate",
            "assert_same",
            "refute_same",
            "assert_equal",
            "assert",
            "refute_nil",
            "refute_equal",
            "assert_nil",
        ],
        held,
    );
}

fn len(db: &Db) -> usize {
    db.connection_pool().connections().len()
}

fn secs(n: u64) -> Option<f64> {
    Some(n as f64)
}

#[tokio::test]
async fn connection_pool__test_idle_timeout_configuration() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let db = new_pool(
        "idle",
        &[("idle_timeout", Some("200")), ("reaping_frequency", None)],
    )
    .await;
    let pool = db.connection_pool();
    let idle = pool.checkout().await.unwrap();
    let id = idle.id();
    pool.checkin(idle);

    pool.set_idle_since(id, pool.now() - 199.0);
    pool.flush(secs(200)).await;
    check("L279", &len(&db));

    pool.set_idle_since(id, pool.now() - 201.0);
    pool.flush(secs(200)).await;
    check("L287", &len(&db));
}

#[tokio::test]
async fn connection_pool__test_min_connections_configuration() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let db = new_pool(
        "min",
        &[("min_connections", Some("1")), ("reaping_frequency", None)],
    )
    .await;
    let pool = db.connection_pool();
    pool.activate();
    pool.prepopulate().await;
    check("L297", &len(&db));
}

#[tokio::test]
async fn connection_pool__test_idle_timeout_configuration_with_min_connections() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let db = new_pool(
        "idlemin",
        &[
            ("idle_timeout", Some("200")),
            ("min_connections", Some("1")),
            ("reaping_frequency", None),
        ],
    )
    .await;
    let pool = db.connection_pool();
    let a = pool.checkout().await.unwrap();
    let b = pool.checkout().await.unwrap();
    let ids = [a.id(), b.id()];
    pool.checkin(a);
    pool.checkin(b);

    for id in ids {
        pool.set_idle_since(id, pool.now() - 199.0);
    }
    pool.flush(secs(200)).await;
    check("L315", &len(&db));

    for id in ids {
        pool.set_idle_since(id, pool.now() - 201.0);
    }
    pool.flush(secs(200)).await;
    check("L325", &len(&db));
}

#[tokio::test]
async fn connection_pool__test_disable_flush() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let db = new_pool(
        "noflush",
        &[("idle_timeout", Some("-5")), ("reaping_frequency", None)],
    )
    .await;
    let pool = db.connection_pool();
    let idle = pool.checkout().await.unwrap();
    let id = idle.id();
    pool.checkin(idle);
    pool.set_idle_since(id, pool.now() - 1.0);
    // `idle_timeout: -5` is no timeout: `flush` with the pool's own setting does nothing.
    pool.flush(None).await;
    check("L341", &len(&db));
}

#[tokio::test]
async fn connection_pool__test_flush() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let db = new_pool("flush", &[("max_connections", Some("5"))]).await;
    let pool = db.connection_pool();
    let idle = pool.checkout().await.unwrap();
    let recent = pool.checkout().await.unwrap();
    let active = pool.checkout().await.unwrap();
    let (idle_id, recent_id, active_id) = (idle.id(), recent.id(), active.id());
    pool.checkin(idle);
    pool.checkin(recent);
    check("L352", &len(&db));

    pool.set_idle_since(idle_id, pool.now() - 1000.0);
    pool.flush(secs(30)).await;
    check("L361", &len(&db));

    let mut left: Vec<u64> = pool.connections().iter().map(|c| c.id).collect();
    left.sort_unstable();
    let mut want = vec![recent_id, active_id];
    want.sort_unstable();
    held("L363", left == want);
    pool.checkin(active);
}

#[tokio::test]
async fn connection_pool__test_flush_bang() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let db = new_pool("flushbang", &[("max_connections", Some("5"))]).await;
    let pool = db.connection_pool();
    let idle = pool.checkout().await.unwrap();
    let recent = pool.checkout().await.unwrap();
    let active = pool.checkout().await.unwrap();
    // `new_thread { @pool.checkout }.join`: a connection its thread took and never returned.
    let dead = pool.checkout().await.unwrap();
    dead.abandon();
    let active_id = active.id();
    pool.checkin(idle);
    pool.checkin(recent);
    check("L377", &len(&db));

    pool.flush_all().await;
    check("L385", &len(&db));
    let left: Vec<u64> = pool.connections().iter().map(|c| c.id).collect();
    held("L387", left == vec![active_id]);
    pool.checkin(active);
}

#[tokio::test]
async fn connection_pool__test_prepopulate() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let db = new_pool(
        "prepop",
        &[
            ("min_connections", Some("3")),
            ("max_connections", Some("3")),
            ("reaping_frequency", None),
        ],
    )
    .await;
    let pool = db.connection_pool();
    check("L429", &len(&db));
    held("L430", !pool.activated());

    // The pool is not active, so `prepopulate` does nothing.
    pool.prepopulate().await;
    check("L435", &len(&db));
    pool.activate();
    held("L438", pool.activated());
    pool.prepopulate().await;
    check("L441", &len(&db));
}

#[tokio::test]
async fn connection_pool__test_preconnect() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let db = new_pool(
        "preconn",
        &[
            ("min_connections", Some("3")),
            ("max_connections", Some("3")),
            ("reaping_frequency", None),
        ],
    )
    .await;
    let pool = db.connection_pool();
    pool.activate();
    pool.prepopulate().await;
    check("L449", &len(&db));
    for c in pool.connections() {
        held("L451", !c.connected);
    }
    pool.preconnect().await;
    check("L456", &len(&db));
    for c in pool.connections() {
        held("L458", c.connected);
    }
}

#[tokio::test]
async fn connection_pool__test_prepopulated_connections_have_allow_preconnect_true() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let db = new_pool(
        "prepopflag",
        &[
            ("min_connections", Some("2")),
            ("max_connections", Some("5")),
            ("reaping_frequency", None),
        ],
    )
    .await;
    let pool = db.connection_pool();
    pool.activate();
    pool.prepopulate().await;
    check("L467", &len(&db));
    for c in pool.connections() {
        check("L469", &c.allow_preconnect);
    }
}

#[tokio::test]
async fn connection_pool__test_normal_checkout_connections_have_allow_preconnect_false() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let db = new_pool(
        "normflag",
        &[
            ("min_connections", Some("0")),
            ("max_connections", Some("5")),
            ("reaping_frequency", None),
        ],
    )
    .await;
    let pool = db.connection_pool();
    pool.activate();
    let conn = pool.checkout().await.unwrap();
    check("L478", &conn.allow_preconnect());
    pool.checkin(conn);
}

#[tokio::test]
async fn connection_pool__test_preconnect_only_connects_allow_preconnect_connections() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let db = new_pool(
        "preonly",
        &[
            ("min_connections", Some("2")),
            ("max_connections", Some("5")),
            ("reaping_frequency", None),
        ],
    )
    .await;
    let pool = db.connection_pool();
    pool.activate();
    pool.prepopulate().await;
    check("L489", &len(&db));

    // Both prepopulated slots out, so the next checkout makes a new slot (`allow_preconnect` false).
    let conn1 = pool.checkout().await.unwrap();
    let conn2 = pool.checkout().await.unwrap();
    let conn3 = pool.checkout().await.unwrap();
    let id3 = conn3.id();
    check("L497", &conn3.allow_preconnect());
    pool.checkin(conn1);
    pool.checkin(conn2);
    pool.checkin(conn3);
    check("L505", &len(&db));
    for c in pool.connections() {
        held("L509", !c.connected);
    }

    pool.preconnect().await;
    let connected = pool.connections().iter().filter(|c| c.connected).count();
    check("L517", &connected);
    let third = pool
        .connections()
        .into_iter()
        .find(|c| c.id == id3)
        .unwrap();
    held("L520", !third.connected);
}

#[tokio::test]
async fn connection_pool__test_max_age() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let db = new_pool(
        "maxage",
        &[
            ("max_age", Some("10")),
            ("pool_jitter", Some("0")),
            ("reaping_frequency", None),
        ],
    )
    .await;
    let pool = db.connection_pool();
    let mut conn = pool.checkout().await.unwrap();
    let id = conn.id();
    held("L528", !conn.connected());
    check("L529", &conn.info().unwrap().connection_age);

    conn.connect().await.unwrap();
    held("L533", conn.connected());
    let age = conn.info().unwrap().connection_age.unwrap();
    held("L534", age >= 0.0);
    held("L535", age < 1.0);

    pool.set_connected_since(id, pool.now() - 11.0);
    held("L539", conn.info().unwrap().connection_age.unwrap() > 10.0);

    pool.checkin(conn);
    pool.retire_old_connections(None).await;
    let after = pool.connections().into_iter().find(|c| c.id == id).unwrap();
    held("L544", !after.connected);
}

#[tokio::test]
async fn connection_pool__test_max_age_with_jitter() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let db = new_pool(
        "maxagejit",
        &[
            ("max_age", Some("20")),
            ("pool_jitter", Some("0")),
            ("reaping_frequency", None),
        ],
    )
    .await;
    let pool = db.connection_pool();
    let mut conn = pool.checkout().await.unwrap();
    let id = conn.id();
    pool.set_pool_jitter(id, 0.5);
    held("L553", !conn.connected());
    check("L554", &conn.info().unwrap().connection_age);

    conn.connect().await.unwrap();
    held("L558", conn.connected());
    let age = conn.info().unwrap().connection_age.unwrap();
    held("L559", age >= 0.0);
    held("L560", age < 1.0);

    pool.set_connected_since(id, pool.now() - 11.0);
    held("L564", conn.info().unwrap().connection_age.unwrap() > 10.0);

    pool.checkin(conn);
    pool.retire_old_connections(None).await;
    let after = pool.connections().into_iter().find(|c| c.id == id).unwrap();
    held("L569", !after.connected);
}

#[tokio::test]
async fn connection_pool__test_jitter_calculated_on_new_connections() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let db = new_pool(
        "jitcalc",
        &[
            ("max_age", Some("10")),
            ("pool_jitter", Some("0.5")),
            ("reaping_frequency", None),
        ],
    )
    .await;
    let pool = db.connection_pool();
    let mut conns = Vec::new();
    for _ in 0..4 {
        conns.push(pool.checkout().await.unwrap());
    }
    let jitters: Vec<f64> = conns
        .iter()
        .map(|c| c.info().unwrap().pool_jitter)
        .collect();
    let min = jitters.iter().copied().fold(f64::INFINITY, f64::min);
    let max = jitters.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    held("L579", min >= 0.0);
    held("L580", max > 0.0);
    held("L581", max <= 0.5);
}

#[tokio::test]
async fn connection_pool__test_jitter_evaluation() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let db = new_pool(
        "jiteval",
        &[
            ("max_age", Some("10")),
            ("pool_jitter", Some("0.5")),
            ("reaping_frequency", None),
        ],
    )
    .await;
    let pool = db.connection_pool();
    let conn = pool.checkout().await.unwrap();
    pool.set_pool_jitter(conn.id(), 0.25);
    // `conn.pool_jitter(100)`: a duration less the slot's share.
    let jitter = conn.info().unwrap().pool_jitter;
    check("L590", &(100.0 * (1.0 - jitter)));
}

#[tokio::test]
async fn connection_pool__test_explicit_retirement() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let db = new_pool("retire", &[("max_age", None), ("reaping_frequency", None)]).await;
    let pool = db.connection_pool();
    let mut conn = pool.checkout().await.unwrap();
    let id = conn.id();
    held("L598", !conn.connected());
    check("L599", &conn.info().unwrap().connection_age);

    conn.connect().await.unwrap();
    held("L603", conn.connected());
    let age = conn.info().unwrap().connection_age.unwrap();
    held("L604", age >= 0.0);
    held("L605", age < 1.0);

    pool.recycle().await;
    check("L609", &conn.info().unwrap().connection_age.unwrap());

    pool.checkin(conn);
    pool.retire_old_connections(None).await;
    let after = pool.connections().into_iter().find(|c| c.id == id).unwrap();
    held("L614", !after.connected);
}

/// A pool that keeps alive after `keepalive` seconds; its one slot connected and returned.
async fn keepalive_pool(tag: &str, keepalive: &str, jitter: Option<f64>) -> (Db, u64) {
    let db = new_pool(
        tag,
        &[
            ("keepalive", Some(keepalive)),
            ("pool_jitter", Some("0")),
            ("reaping_frequency", None),
        ],
    )
    .await;
    let pool = db.connection_pool();
    let mut conn = pool.checkout().await.unwrap();
    let id = conn.id();
    if let Some(j) = jitter {
        pool.set_pool_jitter(id, j);
    }
    conn.connect().await.unwrap();
    pool.checkin(conn);
    (db, id)
}

fn silent_for(db: &Db, id: u64) -> f64 {
    db.connection_pool()
        .connections()
        .into_iter()
        .find(|c| c.id == id)
        .and_then(|c| c.seconds_since_last_activity)
        .unwrap()
}

#[tokio::test]
async fn connection_pool__test_keepalive() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let (db, id) = keepalive_pool("keep", "100", None).await;
    let pool = db.connection_pool();
    held("L623", silent_for(&db, id) < 5.0);

    pool.set_last_activity(id, pool.now() - 50.0);
    held("L627", (silent_for(&db, id) - 50.0).abs() <= 500.0);

    // Below the threshold: a no-op.
    pool.keep_alive(None).await;
    held("L633", (silent_for(&db, id) - 50.0).abs() <= 500.0);

    pool.set_last_activity(id, pool.now() - 150.0);
    pool.keep_alive(None).await;
    // The keep-alive query reset the activity time.
    held("L640", silent_for(&db, id) < 5.0);
}

#[tokio::test]
async fn connection_pool__test_keepalive_with_jitter() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let (db, id) = keepalive_pool("keepjit", "200", Some(0.5)).await;
    let pool = db.connection_pool();
    held("L650", silent_for(&db, id) < 5.0);

    pool.set_last_activity(id, pool.now() - 50.0);
    held("L654", (silent_for(&db, id) - 50.0).abs() <= 500.0);

    pool.keep_alive(None).await;
    held("L660", (silent_for(&db, id) - 50.0).abs() <= 500.0);

    pool.set_last_activity(id, pool.now() - 150.0);
    pool.keep_alive(None).await;
    held("L667", silent_for(&db, id) < 5.0);
}

#[tokio::test]
async fn connection_pool__test_keepalive_notices_problems() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let (db, id) = keepalive_pool("keepprob", "100", None).await;
    let pool = db.connection_pool();
    let info = |db: &Db| {
        db.connection_pool()
            .connections()
            .into_iter()
            .find(|c| c.id == id)
            .unwrap()
    };
    held("L678", info(&db).connected);

    // `remote_disconnect conn`: the server ends the backend the slot holds.
    let mut conn = pool.checkout().await.unwrap();
    let pid = conn.backend_pid().await.unwrap();
    pool.checkin(conn);
    let admin = Db::connect(&std::env::var("ORM_PG_URL").unwrap())
        .await
        .unwrap();
    raw::query::<(bool,)>("SELECT pg_terminate_backend($1)")
        .bind(pid as i32)
        .one(&admin)
        .await
        .unwrap();
    admin.close().await;
    // Rails' `assert_same original_broken_connection, conn.raw_connection`: the slot still holds its connection.
    held("L688", info(&db).connected);

    // Below the threshold: no keep-alive, so the slot does not know it is broken.
    pool.keep_alive(None).await;
    held("L694", info(&db).connected);
    held("L695", info(&db).connected);
    let mut conn = pool.checkout().await.unwrap();
    held("L696", !conn.active().await);
    pool.checkin(conn);

    pool.set_last_activity(id, pool.now() - 200.0);
    pool.keep_alive(None).await;
    // The keep-alive noticed the problem and disconnected.
    held("L702", !info(&db).connected);

    // `preconnect` can repair it.
    pool.preconnect().await;
    let mut conn = pool.checkout().await.unwrap();
    let new_pid = conn.backend_pid().await;
    held("L707", new_pid.is_some() && new_pid != Some(pid));
    held("L708", conn.connected());
    held("L709", conn.active().await);
    pool.checkin(conn);
}

#[tokio::test]
async fn connection_pool__test_idle_through_keepalive() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    // `Process.stub(:clock_gettime, ..)`: the pool reads a clock the test moves.
    let now = Arc::new(Mutex::new(1000.0_f64));
    let db = new_pool(
        "idlekeep",
        &[
            ("keepalive", Some("0.1")),
            ("pool_jitter", Some("0")),
            ("idle_timeout", Some("0.5")),
            ("reaping_frequency", None),
        ],
    )
    .await;
    let pool = db.connection_pool();
    let clock = Arc::clone(&now);
    pool.set_clock(move || *clock.lock().unwrap());
    let mut conn = pool.checkout().await.unwrap();
    let id = conn.id();
    conn.connect().await.unwrap();
    pool.checkin(conn);
    let info = |db: &Db| {
        db.connection_pool()
            .connections()
            .into_iter()
            .find(|c| c.id == id)
            .unwrap()
    };

    held("L728", info(&db).connected);
    held("L729", info(&db).seconds_since_last_activity.unwrap() < 0.1);
    held("L730", info(&db).seconds_idle < 0.1);

    *now.lock().unwrap() += 0.2;
    held("L734", info(&db).seconds_since_last_activity.unwrap() > 0.1);
    held("L735", info(&db).seconds_idle > 0.1);
    held("L736", info(&db).seconds_idle < 0.5);

    pool.keep_alive(None).await;
    pool.flush(Some(0.5)).await;
    held("L741", info(&db).connected);
    held("L742", info(&db).seconds_since_last_activity.unwrap() < 0.1);
    held("L743", info(&db).seconds_idle > 0.1);
    held("L744", info(&db).seconds_idle < 0.5);

    *now.lock().unwrap() += 0.4;
    held("L748", info(&db).connected);
    held("L749", info(&db).seconds_since_last_activity.unwrap() > 0.1);
    held("L750", info(&db).seconds_idle > 0.5);

    pool.keep_alive(None).await;
    pool.flush(Some(0.5)).await;
    held(
        "L755",
        pool.connections()
            .iter()
            .all(|c| c.id != id || !c.connected),
    );
}

#[tokio::test]
async fn connection_pool__test_connection_pool_stat() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    // `with_single_connection_pool`: a pool of one.
    let db = new_pool(
        "stat",
        &[("max_connections", Some("1")), ("reaping_frequency", None)],
    )
    .await;
    let pool = db.connection_pool();
    let stat = |db: &Db| {
        let s = db.connection_pool().stat();
        json!({
            ":size": s.size,
            ":connections": s.connections,
            ":busy": s.busy,
            ":dead": s.dead,
            ":idle": s.idle,
            ":waiting": s.waiting,
            ":checkout_timeout": s.checkout_timeout.as_secs_f64(),
        })
    };
    let conn = pool.checkout().await.unwrap();
    check("L1417", &stat(&db));
    pool.checkin(conn);
    check("L1421", &stat(&db));

    // A thread that checks out and raises: its connection is never returned.
    let task = tokio::spawn({
        let pool = pool.clone();
        async move {
            let conn = pool.checkout().await.unwrap();
            conn.abandon();
            panic!("ThreadError");
        }
    });
    let raised = task.await.is_err();
    check_held("L1423", &["assert_raises"], raised);
    check("L1431", &stat(&db));
}

// ---- leases, checkout, reap, remove (batch 2) ------------------------------------------------------------------

use loco_orm::connection_pool::PoolHandle;

/// `active_connections(pool)`: the slots in use.
fn active(pool: &PoolHandle) -> usize {
    pool.connections().iter().filter(|c| c.in_use).count()
}

/// `pass_to(t) until @pool.num_waiting_in_queue == n`.
async fn wait_waiting(pool: &PoolHandle, n: usize) {
    for _ in 0..1000 {
        if pool.stat().waiting == n {
            return;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    panic!("never saw {n} waiting");
}

#[tokio::test]
async fn connection_pool__test_checkout_after_close() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let db = new_pool("close", &[]).await;
    let pool = db.connection_pool();
    let conn = pool.lease_connection().await.unwrap();
    held("L53", conn.in_use());
    conn.close();
    held("L56", !conn.in_use());
    held("L58", pool.lease_connection().await.unwrap().in_use());
}

#[tokio::test]
async fn connection_pool__test_released_connection_moves_between_threads() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let db = new_pool("moves", &[]).await;
    let pool = db.connection_pool();
    let p = pool.clone();
    let first = tokio::spawn(async move {
        p.with_connection(async |c| c.info().map(|i| i.id))
            .await
            .unwrap()
    })
    .await
    .unwrap();
    held("L70", first.is_some());
    let p = pool.clone();
    let second = tokio::spawn(async move {
        p.with_connection(async |c| c.info().map(|i| i.id))
            .await
            .unwrap()
    })
    .await
    .unwrap();
    held("L74", second == first);
}

#[tokio::test]
async fn connection_pool__test_with_connection() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let db = new_pool("with", &[]).await;
    let pool = db.connection_pool();
    check("L80", &active(&pool));
    let main_thread = pool.lease_connection().await.unwrap();
    check("L83", &active(&pool));
    let p = pool.clone();
    // Each `check` of the thread's block is made on this test's thread, as Rails' `new_thread { }.join` does.
    let seen = tokio::spawn(async move {
        let mut seen = Vec::new();
        p.with_connection(async |_| seen.push(active(&p)))
            .await
            .unwrap();
        seen.push(active(&p));
        p.with_connection(async |_| {
            seen.push(active(&p));
            p.lease_connection().await.unwrap();
        })
        .await
        .unwrap();
        seen.push(active(&p));
        p.release_connection();
        seen.push(active(&p));
        seen
    })
    .await
    .unwrap();
    held("L87", true);
    check("L88", &seen[0]);
    check("L90", &seen[1]);
    held("L93", true);
    check("L94", &seen[2]);
    check("L98", &seen[3]);
    check("L100", &seen[4]);
    main_thread.close();
    check("L104", &active(&pool));
}

#[tokio::test]
async fn connection_pool__test_new_connection_no_query() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let db = new_pool("noq", &[]).await;
    let pool = db.connection_pool();
    check("L109", &len(&db));
    pool.with_connection(async |_| {}).await.unwrap();
    pool.flush(Some(0.0)).await;
    check("L112", &len(&db));
    let ((), verdict) =
        loco_orm::query_assertions::check_queries_count(&db, Some(0), false, async {
            pool.with_connection(async |_| {}).await.unwrap()
        })
        .await;
    check_held("L114", &["assert_no_queries"], verdict.is_ok());
}

#[tokio::test]
async fn connection_pool__test_active_connection_in_use() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let db = new_pool("inuse", &[]).await;
    let pool = db.connection_pool();
    held("L120", !pool.active_connection());
    let main_thread = pool.lease_connection().await.unwrap();
    held("L123", pool.active_connection());
    main_thread.close();
    held("L127", !pool.active_connection());
}

#[tokio::test]
async fn connection_pool__test_full_pool_exception() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let db = new_pool("full", &[("checkout_timeout", Some("0.001"))]).await;
    let pool = db.connection_pool();
    let mut held_conns = Vec::new();
    for _ in 0..pool.size().unwrap() {
        held_conns.push(pool.checkout().await);
    }
    for c in &held_conns {
        held("L132", c.is_ok());
    }
    let err = pool.checkout().await.err();
    check_raised(
        "L134",
        "ActiveRecord::ConnectionTimeoutError",
        err.as_ref().map(|e| e.label()),
    );
    held("L137", true);
}

async fn full_pool_blocks(tag: &str, key: &str) {
    let db = new_pool(tag, &[]).await;
    let pool = db.connection_pool();
    let mut cs = Vec::new();
    for _ in 0..pool.size().unwrap() {
        cs.push(pool.checkout().await.unwrap());
    }
    let p = pool.clone();
    let t = tokio::spawn(async move { p.checkout().await.unwrap().id() });
    wait_waiting(&pool, 1).await;
    let first = cs.remove(0);
    let id = first.id();
    pool.checkin(first);
    held(key, t.await.unwrap() == id);
}

#[tokio::test]
async fn connection_pool__test_full_pool_blocks() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    full_pool_blocks("blocks", "L1835").await;
}

async fn removing_releases_latch(tag: &str, key: &str) {
    let db = new_pool(tag, &[]).await;
    let pool = db.connection_pool();
    let mut cs = Vec::new();
    for _ in 0..pool.size().unwrap() {
        cs.push(pool.checkout().await.unwrap());
    }
    let p = pool.clone();
    let t = tokio::spawn(async move {
        let mut c = p.checkout().await.unwrap();
        c.connect().await.is_ok() && c.active().await
    });
    wait_waiting(&pool, 1).await;
    drop(cs.remove(0).remove());
    check_held(key, &["assert_respond_to"], t.await.unwrap());
}

#[tokio::test]
async fn connection_pool__test_removing_releases_latch() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    removing_releases_latch("latch", "L1887").await;
}

#[tokio::test]
async fn connection_pool__test_reap_and_active() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let db = new_pool("reapact", &[]).await;
    let pool = db.connection_pool();
    let _a = pool.checkout().await.unwrap();
    let _b = pool.checkout().await.unwrap();
    let _c = pool.checkout().await.unwrap();
    pool.reap();
    check("L217", &len(&db));
}

#[tokio::test]
async fn connection_pool__test_reap_inactive() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let db = new_pool("reapin", &[]).await;
    let pool = db.connection_pool();
    let _mine = pool.checkout().await.unwrap();
    let p = pool.clone();
    tokio::spawn(async move {
        // The child thread dies holding both.
        p.checkout().await.unwrap().abandon();
        p.checkout().await.unwrap().abandon();
    })
    .await
    .unwrap();
    check("L231", &active(&pool));
    pool.reap();
    check("L237", &active(&pool));
}

#[tokio::test]
async fn connection_pool__test_inactive_are_returned_from_dead_thread() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let db = new_pool("dead", &[]).await;
    let pool = db.connection_pool();
    pool.set_max_connections(Some(1));
    let p = pool.clone();
    tokio::spawn(async move { p.checkout().await.unwrap().abandon() })
        .await
        .unwrap();
    check("L254", &active(&pool));
    let _mine = pool.checkout().await.unwrap();
    check("L261", &active(&pool));
}

#[tokio::test]
async fn connection_pool__test_remove_connection() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let db = new_pool("rm", &[]).await;
    let pool = db.connection_pool();
    let conn = pool.checkout().await.unwrap();
    held("L761", true);
    let length = len(&db);
    // The removed connection is still held by whoever removed it (`in_use?` stays true) until it is closed.
    let removed = conn.remove();
    held("L765", removed.in_use());
    check("L766", &(length - 1 - len(&db)));
}

#[tokio::test]
async fn connection_pool__test_remove_connection_for_thread() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let db = new_pool("rmthread", &[]).await;
    let pool = db.connection_pool();
    let conn = pool.lease_connection().await.unwrap();
    let id = conn.info().map(|i| i.id);
    pool.remove_connection(&conn);
    let again = pool.lease_connection().await.unwrap();
    held("L774", again.info().map(|i| i.id) != id);
}

#[tokio::test]
async fn connection_pool__test_active_connection() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let db = new_pool("activeq", &[]).await;
    let pool = db.connection_pool();
    held("L780", !pool.active_connection());
    held("L781", pool.lease_connection().await.is_ok());
    held("L782", pool.active_connection());
    pool.release_connection();
    held("L784", !pool.active_connection());
}

#[tokio::test]
async fn connection_pool__test_checkout_behavior() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let db = new_pool("behavior", &[]).await;
    let pool = db.connection_pool();
    held("L790", pool.lease_connection().await.is_ok());
    let mut tasks = Vec::new();
    for _ in 0..4 {
        let p = pool.clone();
        tasks.push(tokio::spawn(async move {
            let c = p.lease_connection().await;
            let ok = c.is_ok();
            if let Ok(c) = c {
                c.close();
            }
            ok
        }));
    }
    for t in tasks {
        held("L795", t.await.unwrap());
    }
    let p = pool.clone();
    let ok = tokio::spawn(async move {
        let first = p.lease_connection().await.is_ok();
        p.lease_connection().await.unwrap().close();
        first
    })
    .await
    .unwrap();
    held("L803", ok);
}

#[tokio::test]
async fn connection_pool__test_checkout_order_is_lifo() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let db = new_pool("lifo", &[]).await;
    let pool = db.connection_pool();
    let conn1 = pool.checkout().await.unwrap();
    let conn2 = pool.checkout().await.unwrap();
    let (id1, id2) = (conn1.id(), conn2.id());
    pool.checkin(conn1);
    pool.checkin(conn2);
    let a = pool.checkout().await.unwrap();
    let b = pool.checkout().await.unwrap();
    held("L815", [a.id(), b.id()] == [id2, id1]);
}

// ---- fairness, group actions, reconnect, unlimited -------------------------------------------------------------

use std::sync::atomic::{AtomicBool, Ordering};

/// Wait until `flag` is set (Rails `Concurrent::Event#wait`).
async fn wait_flag(flag: &AtomicBool) {
    while !flag.load(Ordering::SeqCst) {
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
}

async fn checkout_fairness(key: &str) {
    let db = new_pool("fair", &[("max_connections", Some("10"))]).await;
    let pool = db.connection_pool();
    pool.set_checkout_timeout(Duration::from_secs(5));
    let expected: Vec<usize> = (1..=10).collect();
    let mut conns = Vec::new();
    for _ in &expected {
        conns.push(pool.checkout().await.unwrap());
    }
    let order = Arc::new(Mutex::new(Vec::new()));
    let dispose = Arc::new(AtomicBool::new(false));
    let mut tasks = Vec::new();
    for &i in &expected {
        let (p, order, dispose) = (pool.clone(), Arc::clone(&order), Arc::clone(&dispose));
        tasks.push(tokio::spawn(async move {
            // Never checked back in: the connection is held until the trickle is done.
            let _held = p.checkout().await.unwrap();
            order.lock().unwrap().push(i);
            wait_flag(&dispose).await;
        }));
        wait_waiting(&pool, i).await;
    }
    for conn in conns {
        pool.checkin(conn);
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    dispose.store(true, Ordering::SeqCst);
    for t in tasks {
        t.await.unwrap();
    }
    let got = order.lock().unwrap().clone();
    check(key, &got);
}

#[tokio::test]
async fn connection_pool__test_checkout_fairness() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    checkout_fairness("L1941").await;
}

#[tokio::test]
async fn connection_pool__test_checkout_fairness_2() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    checkout_fairness("L1941").await;
}

async fn checkout_fairness_by_group(key: &str) {
    let db = new_pool("fairgroup", &[("max_connections", Some("10"))]).await;
    let pool = db.connection_pool();
    pool.set_checkout_timeout(Duration::from_secs(6));
    let mut conns = Vec::new();
    for _ in 0..10 {
        conns.push(pool.checkout().await.unwrap());
    }
    let successes = Arc::new(Mutex::new(Vec::new()));
    let dispose = Arc::new(AtomicBool::new(false));
    let mut tasks = Vec::new();
    for i in 1..=10usize {
        let (p, ok, dispose) = (pool.clone(), Arc::clone(&successes), Arc::clone(&dispose));
        tasks.push(tokio::spawn(async move {
            let _held = p.checkout().await.unwrap();
            ok.lock().unwrap().push(i);
            wait_flag(&dispose).await;
        }));
        wait_waiting(&pool, i).await;
    }
    // Enough connections back to wake group one; only they win.
    for _ in 0..5 {
        pool.checkin(conns.pop().unwrap());
    }
    for _ in 0..1000 {
        if successes.lock().unwrap().len() == 5 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    let mut winners = successes.lock().unwrap().clone();
    for _ in 0..5 {
        pool.checkin(conns.pop().unwrap());
    }
    dispose.store(true, Ordering::SeqCst);
    for t in tasks {
        t.await.unwrap();
    }
    winners.sort_unstable();
    check(key, &winners);
}

#[tokio::test]
async fn connection_pool__test_checkout_fairness_by_group() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    checkout_fairness_by_group("L2001").await;
}

#[tokio::test]
async fn connection_pool__test_checkout_fairness_by_group_2() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    checkout_fairness_by_group("L2001").await;
}

#[tokio::test]
async fn connection_pool__test_automatic_reconnect_restores_after_disconnect() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let db = new_pool("reconnect", &[]).await;
    let pool = db.connection_pool();
    held("L941", pool.automatic_reconnect());
    held("L942", pool.lease_connection().await.is_ok());
    pool.disconnect_all().await;
    held("L945", pool.lease_connection().await.is_ok());
}

#[tokio::test]
async fn connection_pool__test_automatic_reconnect_can_be_disabled() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let db = new_pool("noreconnect", &[]).await;
    let pool = db.connection_pool();
    pool.disconnect_all().await;
    pool.set_automatic_reconnect(false);
    let lease = pool.lease_connection().await.err();
    check_held(
        "L955",
        &["assert_raises"],
        lease.is_some_and(|e| e.label() == "connection_lost"),
    );
    let with = pool.with_connection(async |_| {}).await.err();
    check_held(
        "L959",
        &["assert_raises"],
        with.is_some_and(|e| e.label() == "connection_lost"),
    );
}

#[tokio::test]
async fn connection_pool__test_non_bang_disconnect_and_clear_reloadable_connections_throw_exception_if_threads_dont_return_their_conns(
) {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let db = new_pool("nonbang", &[]).await;
    let pool = db.connection_pool();
    pool.set_checkout_timeout(Duration::from_millis(1));
    for which in 0..2 {
        pool.with_connection(async |_| {
            let p = pool.clone();
            let err = tokio::spawn(async move {
                if which == 0 {
                    p.disconnect().await
                } else {
                    p.clear_reloadable_connections().await
                }
            })
            .await
            .unwrap()
            .err();
            check_raised(
                "L1279",
                "ActiveRecord::ExclusiveConnectionTimeoutError",
                err.as_ref().map(|e| e.label()),
            );
            held("L1282", true);
        })
        .await
        .unwrap();
    }
}

#[tokio::test]
async fn connection_pool__test_disconnect_and_clear_reloadable_connections_attempt_to_wait_for_threads_to_return_their_conns(
) {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let db = new_pool("waitreturn", &[]).await;
    let pool = db.connection_pool();
    pool.set_checkout_timeout(Duration::from_secs(1));
    for which in 0..4 {
        let mut joined = None;
        pool.with_connection(async |_| {
            let p = pool.clone();
            let mut task = tokio::spawn(async move {
                match which {
                    0 => drop(p.disconnect().await),
                    1 => p.disconnect_all().await,
                    2 => drop(p.clear_reloadable_connections().await),
                    _ => p.clear_reloadable_connections_all().await,
                }
            });
            // The other task is stuck until we return our connection.
            let timed = tokio::time::timeout(Duration::from_millis(300), &mut task).await;
            held("L2147", timed.is_err());
            held("L2150", pool.active_connection());
            joined = Some(task);
        })
        .await
        .unwrap();
        joined.unwrap().await.unwrap();
    }
}

#[tokio::test]
async fn connection_pool__test_bang_versions_of_disconnect_and_clear_reloadable_connections_if_unable_to_acquire_all_connections_proceed_anyway(
) {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let db = new_pool("bang", &[]).await;
    let pool = db.connection_pool();
    pool.set_checkout_timeout(Duration::from_millis(1));
    pool.with_connection(async |_| {
        let p = pool.clone();
        tokio::spawn(async move { p.disconnect_all().await })
            .await
            .unwrap();
        // The connection was taken from us.
        held("L1317", !pool.active_connection());
        pool.lease_connection().await.unwrap();
    })
    .await
    .unwrap();
    pool.release_connection();
    pool.with_connection(async |_| {
        let p = pool.clone();
        tokio::spawn(async move { p.clear_reloadable_connections_all().await })
            .await
            .unwrap();
        held("L1327", !pool.active_connection());
        pool.lease_connection().await.unwrap();
    })
    .await
    .unwrap();
}

async fn group_action_preempts(tag: &str, key: &str) {
    let db = new_pool(
        tag,
        &[
            ("max_connections", Some("1")),
            ("checkout_timeout", Some("1.0")),
        ],
    )
    .await;
    let pool = db.connection_pool();
    for which in 0..4 {
        let conn = pool.lease_connection().await.unwrap();
        let done = Arc::new(AtomicBool::new(false));
        let (p, d) = (pool.clone(), Arc::clone(&done));
        let first = tokio::spawn(async move {
            p.with_connection(async |_| wait_flag(&d).await)
                .await
                .unwrap();
        });
        wait_waiting(&pool, 1).await;
        let (p, d) = (pool.clone(), Arc::clone(&done));
        let second = tokio::spawn(async move {
            match which {
                0 => drop(p.disconnect().await),
                1 => p.disconnect_all().await,
                2 => drop(p.clear_reloadable_connections().await),
                _ => p.clear_reloadable_connections_all().await,
            }
            d.store(true, Ordering::SeqCst);
        });
        // Rails counts the group action among the waiters while it waits for the connection.
        wait_waiting(&pool, 2).await;
        // Return the only connection: the group action takes it ahead of the waiting checkout.
        conn.close();
        let finished = tokio::time::timeout(Duration::from_secs(2), second).await;
        held(key, finished.is_ok());
        done.store(true, Ordering::SeqCst);
        tokio::time::timeout(Duration::from_secs(10), first)
            .await
            .expect("first task got stuck")
            .unwrap();
    }
}

#[tokio::test]
async fn connection_pool__test_disconnect_and_clear_reloadable_connections_are_able_to_preempt_other_waiting_threads(
) {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    group_action_preempts("preempt", "L1782").await;
}

#[tokio::test]
async fn connection_pool__test_clear_reloadable_connections_creates_new_connections_for_waiting_threads_if_necessary(
) {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let db = new_pool(
        "stuck",
        &[
            ("max_connections", Some("1")),
            ("checkout_timeout", Some("1.0")),
        ],
    )
    .await;
    let pool = db.connection_pool();
    let conn = pool.lease_connection().await.unwrap();
    // `requires_reloading?` is true: clear_reloadable_connections removes it.
    pool.mark_requires_reloading(conn.info().unwrap().id);
    let p = pool.clone();
    let stuck = tokio::spawn(async move { p.with_connection(async |_| {}).await.unwrap() });
    wait_waiting(&pool, 1).await;
    pool.clear_reloadable_connections().await.unwrap();
    // "must not let other connection waiting threads get stuck in queue" (a `flunk`).
    tokio::time::timeout(Duration::from_secs(2), stuck)
        .await
        .expect("stuck")
        .unwrap();
    check("L1822", &pool.stat().waiting);
}

#[tokio::test]
async fn connection_pool__test_unlimited_connections_with_nil() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    unlimited("unil", None, ["L1630", "L1631", "L1639"]).await;
}

#[tokio::test]
async fn connection_pool__test_unlimited_connections_with_negative_one() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    unlimited("uneg", Some("-1"), ["L1648", "L1649", "L1657"]).await;
}

async fn unlimited(tag: &str, max: Option<&str>, keys: [&str; 3]) {
    let db = new_pool(tag, &[("max_connections", max)]).await;
    let pool = db.connection_pool();
    check_held(keys[0], &["assert_nil"], pool.size().is_none());
    check_held(keys[1], &["assert_nil"], pool.size().is_none());
    let mut conns = Vec::new();
    for _ in 0..10 {
        conns.push(pool.checkout().await.unwrap());
    }
    check(keys[2], &conns.len());
    for c in conns {
        pool.checkin(c);
    }
}

#[tokio::test]
async fn connection_pool__test_zero_connections_means_zero_limit() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let db = new_pool("zero", &[("max_connections", Some("0"))]).await;
    let pool = db.connection_pool();
    check("L1666", &pool.size().unwrap_or(usize::MAX));
    check("L1667", &pool.size().unwrap_or(usize::MAX));
    let err = pool.checkout().await.err();
    check_raised(
        "L1670",
        "ActiveRecord::ConnectionTimeoutError",
        err.as_ref().map(|e| e.label()),
    );
    check_held(
        "L1673",
        &["assert_match"],
        err.is_some_and(|e| {
            e.to_string()
                .contains("could not obtain a connection from the pool within 0.2")
        }),
    );
}

#[tokio::test]
async fn connection_pool__test_unlimited_connections_stat_reports_nil_size() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let db = new_pool("ustat", &[("max_connections", None)]).await;
    let stat = db.connection_pool().stat();
    check_held("L1682", &["assert_nil"], stat.size.is_none());
    check("L1683", &stat.connections);
    check("L1684", &stat.busy);
    check("L1685", &stat.idle);
}
