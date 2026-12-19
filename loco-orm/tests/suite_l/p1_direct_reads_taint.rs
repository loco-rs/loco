//! P1: a TEMP object (or an ATTACH) lives on one connection, which a read connection of its own cannot see.
//! Once any statement makes one, every read goes back to sqlx for the rest of the process. This is its own test
//! binary because the switch is process-wide.
#![cfg(all(feature = "sqlite", target_os = "linux"))]
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use crate::scratch;
use loco_orm::pool_settings::PoolSettings;
use loco_orm::raw;
use loco_orm::{ConnectOptions, Db};

#[tokio::test]
async fn a_temp_table_that_shadows_a_real_one_is_what_the_pool_reads() {
    let path = scratch::path(format!("loco-orm-p1-taint-{}.db", std::process::id()));
    let settings = PoolSettings::from_pairs(&[
        ("min_connections", Some("0")),
        ("max_connections", Some("1")),
    ])
    .unwrap();
    let db = Db::connect_with(
        settings.apply(ConnectOptions::new(format!("sqlite://{}", path.display()))),
    )
    .await
    .unwrap();
    raw::execute("CREATE TABLE p1_t (x INTEGER)")
        .run()
        .on(&db)
        .await
        .unwrap();
    raw::execute("INSERT INTO p1_t VALUES (1)")
        .run()
        .on(&db)
        .await
        .unwrap();
    let rows = || {
        raw::query::<(i64,)>("SELECT x FROM p1_t ORDER BY x")
            .all()
            .on(&db)
    };
    assert_eq!(rows().await.unwrap(), vec![(1,)]);

    // The only connection now has a TEMP table of the same name, which shadows the real one.
    raw::execute("CREATE TEMP TABLE p1_t (x INTEGER)")
        .run()
        .on(&db)
        .await
        .unwrap();
    raw::execute("INSERT INTO p1_t VALUES (2), (3)")
        .run()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(rows().await.unwrap(), vec![(2,), (3,)]);
}
