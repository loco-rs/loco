//! D2040: pool-config rows without a same-named test, mapped by behaviour. Keepalive together
//! with a jittered `max_age` (`test_keepalive_with_jitter`, `test_keepalive_notices_problems`):
//! the timer drops a dead connection, the next statement is served by a fresh one; a live
//! connection is left alone (`test_idle_through_keepalive`).
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::time::Duration;

use loco_orm::{raw, ConnectOptions, Db};

async fn pid(db: &Db) -> i32 {
    raw::query::<(i32,)>("SELECT pg_backend_pid()")
        .one()
        .on(db)
        .await
        .unwrap()
        .0
}

#[tokio::test]
async fn keepalive_with_max_age_jitter_replaces_a_dead_connection_and_spares_a_live_one() {
    let Ok(url) = crate::common::pg_test_url() else {
        eprintln!("ea_pool_keepalive: ORM_PG_URL is not set; skipped");
        return;
    };
    let db = Db::connect_with(
        ConnectOptions::new(&url)
            .max_connections(1)
            .max_lifetime(Some(Duration::from_secs(600)))
            .max_age_jitter(0.5)
            .keepalive_interval(Some(Duration::from_millis(100))),
    )
    .await
    .unwrap();
    let admin = Db::connect(&url).await.unwrap();

    // Live: several keepalive rounds pass and the same backend still serves.
    let first = pid(&db).await;
    tokio::time::sleep(Duration::from_millis(450)).await;
    assert_eq!(
        pid(&db).await,
        first,
        "keepalive replaced a live connection"
    );

    // Dead: the timer notices, the next statement gets a new backend.
    raw::query::<(bool,)>("SELECT pg_terminate_backend($1)")
        .bind(first)
        .one()
        .on(&admin)
        .await
        .unwrap();
    tokio::time::sleep(Duration::from_millis(600)).await;
    assert_ne!(pid(&db).await, first, "the dead connection was kept");
    db.close().await;
    admin.close().await;
}
