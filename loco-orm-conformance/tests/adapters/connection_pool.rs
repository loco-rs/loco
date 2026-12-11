//! `connection_pool_test.rb` (unit XD, D2312): the pool-config rows (idle timeout, minimum, flush,
//! prepopulate, preconnect, `max_age` with jitter, keepalive, `stat`). Each test builds the pool with
//! `new_pool_with_options`'s settings, as Rails does, and works it through `Db::connection_pool()`.
//! `instance_variable_set(:@idle_since, ..)` and its kin are `PoolHandle::set_*`; Rails' `Process.clock_gettime`
//! stubs are `PoolHandle::set_clock`. A pool opens lazily (`ConnectOptions::lazy_pool`): no slot, not active.
use std::sync::{Arc, Mutex};
use std::time::Duration;

use loco_orm::pool_settings::PoolSettings;
use loco_orm::{ConnectOptions, Db};
use loco_orm_conformance::oracle::{check_held, rails_skipped, Dialect};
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
