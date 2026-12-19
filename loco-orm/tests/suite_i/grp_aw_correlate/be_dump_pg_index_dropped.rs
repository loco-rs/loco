//! A schema dump taken while indexes are created and dropped does not fail: an index that vanishes
//! between the catalog rows and `pg_get_indexdef` has no definition and is left out of the dump. The
//! live run needs `ORM_PG_URL`.

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use loco_orm::migrate::DumpOptions;
use loco_orm::prelude::*;
use loco_orm::raw;

#[tokio::test]
async fn dump_survives_indexes_dropped_while_read() -> Result<()> {
    let Ok(url) = crate::common::pg_test_url() else {
        eprintln!("be_dump_pg_index_dropped: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    let churn = Db::connect(&url).await?;
    raw::execute("DROP TABLE IF EXISTS be_dump_idx_churn")
        .run()
        .on(&db)
        .await?;
    raw::execute("CREATE TABLE be_dump_idx_churn (id bigserial PRIMARY KEY, a int, b int)")
        .run()
        .on(&db)
        .await?;

    let stop = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&stop);
    let worker = tokio::spawn(async move {
        let mut n = 0_u32;
        while !flag.load(Ordering::Relaxed) {
            for sql in [
                "CREATE INDEX be_dump_idx_churn_a ON be_dump_idx_churn (a)",
                "CREATE INDEX be_dump_idx_churn_b ON be_dump_idx_churn (b)",
                "DROP INDEX be_dump_idx_churn_a",
                "DROP INDEX be_dump_idx_churn_b",
            ] {
                raw::execute(sql).run().on(&churn).await.unwrap();
            }
            n += 1;
        }
        n
    });

    let mut dumps = 0;
    for _ in 0..200 {
        let dump = db
            .dump_schema(&DumpOptions::new().only(&["be_dump_idx_churn"]))
            .await?
            .render();
        // The primary key is never dropped, so the table is always there.
        assert!(dump.contains("be_dump_idx_churn"), "{dump}");
        dumps += 1;
    }
    stop.store(true, Ordering::Relaxed);
    let churned = worker.await.unwrap();
    assert!(dumps > 0 && churned > 0);
    raw::execute("DROP TABLE be_dump_idx_churn")
        .run()
        .on(&db)
        .await?;
    Ok(())
}
