//! Cursor reads under `preventing_writes()` (unit BE, D2067): Rails
//! `PostgreSQLAdapterPreventWritesTest#test_doesnt_error_when_a_read_query_with_cursors_is_called_while_preventing_writes`.
//! `DECLARE`/`FETCH`/`MOVE`/`CLOSE` are reads; a write in the same block is still refused.
//! Postgres only (`ORM_PG_URL`); the pure predicate runs everywhere.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::prelude::*;
use loco_orm::raw;

#[model(table_name = "be_pw_cursor")]
pub struct Row {
    pub id: Id<Row>,
    pub name: String,
}

#[tokio::test]
async fn postgres_cursor_reads_pass_the_guard() {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("ORM_PG_URL is not set; the Postgres run is skipped");
        return;
    };
    let db = Db::connect(&url).await.unwrap();
    for s in [
        "DROP TABLE IF EXISTS be_pw_cursor",
        "CREATE TABLE be_pw_cursor (id bigserial PRIMARY KEY, name text NOT NULL)",
        "INSERT INTO be_pw_cursor(name) VALUES ('a'), ('b'), ('c')",
    ] {
        raw::execute(s).run().on(&db).await.unwrap();
    }

    let out: Result<()> = db
        .transaction(async |tx| {
            let g = tx.preventing_writes();
            for sql in [
                "DECLARE be_c CURSOR FOR SELECT * FROM be_pw_cursor ORDER BY id",
                "FETCH 1 FROM be_c",
                "MOVE FORWARD 1 IN be_c",
                "/* lead */ FETCH NEXT FROM be_c",
                "-- lead\nFETCH PRIOR FROM be_c",
                "CLOSE be_c",
                "declare be_d cursor with hold for select 1",
                "close be_d",
            ] {
                raw::execute(sql)
                    .run()
                    .on(&g)
                    .await
                    .map_or_else(|e| panic!("{sql}: {e:?}"), |_| ());
            }
            // The guard still refuses a write in the same block.
            let w = raw::execute("INSERT INTO be_pw_cursor(name) VALUES ('z')")
                .run()
                .on(&g)
                .await;
            assert!(matches!(w, Err(Error::ReadOnly { .. })), "{w:?}");
            Ok(())
        })
        .await;
    out.unwrap();
    assert_eq!(Row::query().count().on(&db).await.unwrap(), 3);
    raw::execute("DROP TABLE be_pw_cursor")
        .run()
        .on(&db)
        .await
        .unwrap();
}
