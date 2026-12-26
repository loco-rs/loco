//! A transaction whose rollback is cut short because its runtime ends, while the pool lives on (a test
//! of an app that is held in a static): its locks go all the same.

use std::time::Duration;

#[cfg(feature = "postgres")]
use crate::common;
#[cfg(feature = "sqlite")]
use crate::scratch;
use loco_orm::{raw, ConnectOptions, Db};

fn runtime() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
}

async fn run(db: &Db, sql: &str) -> loco_orm::Result<()> {
    raw::execute(sql).run().on(db).await.map(|_| ())
}

fn the_locks_are_gone(url: &str) {
    for pinned in [false, true] {
        let first = runtime();
        let db = first.block_on(async {
            let db = Db::connect(url).await.unwrap();
            run(&db, "CREATE TABLE runtime_ended (id INTEGER)")
                .await
                .unwrap();
            let insert = "INSERT INTO runtime_ended VALUES (1)";
            if pinned {
                let pin = db.pinned().await.unwrap();
                run(&pin, insert).await.unwrap();
                pin.__end_pin();
            } else {
                let tx = db.begin().await.unwrap();
                raw::execute(insert).run().on(&tx).await.unwrap();
                drop(tx);
            }
            db
        });
        // The rollback has not run: nothing was awaited since.
        drop(first);
        runtime().block_on(async {
            let options = ConnectOptions::new(url).lock_timeout(Some(Duration::from_secs(2)));
            let other = Db::connect_with(options).await.unwrap();
            let dropped = run(&other, "DROP TABLE runtime_ended").await;
            assert!(dropped.is_ok(), "pinned: {pinned}: {dropped:?}");
            // The pool still works, on a runtime that lives.
            run(&db, "SELECT 1").await.unwrap();
            assert_eq!(db.pool_status().size, 1);
        });
    }
}

#[cfg(feature = "sqlite")]
#[test]
fn sqlite() {
    let path = scratch::path(format!("loco-orm-runtime-ended-{}.db", std::process::id()));
    the_locks_are_gone(&format!("sqlite://{}", path.display()));
}

#[cfg(feature = "postgres")]
#[test]
fn postgres() {
    let made = runtime().block_on(common::pg_database("runtime_ended"));
    if let Some((_db, url)) = made {
        the_locks_are_gone(&url);
    }
}
