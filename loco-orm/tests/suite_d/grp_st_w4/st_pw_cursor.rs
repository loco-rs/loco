//! `postgresql_adapter_prevent_writes_test#test_doesnt_error_when_a_read_query_with_cursors_is_called_while_preventing_writes`
//! (ST, D1425): DECLARE, MOVE, FETCH and CLOSE pass the write guard; an INSERT in the same
//! guarded transaction is refused.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::prelude::*;
use loco_orm::raw;

#[model(table_name = "st_pw_cursor")]
pub struct Row {
    pub id: Id<Row>,
    pub name: String,
}

#[tokio::test]
async fn cursor_statements_pass_the_guard() {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("skip: ORM_PG_URL not set");
        return;
    };
    let db = Db::connect(&url).await.unwrap();
    for sql in [
        "DROP TABLE IF EXISTS st_pw_cursor",
        "CREATE TABLE st_pw_cursor (id bigserial PRIMARY KEY, name text NOT NULL)",
        "INSERT INTO st_pw_cursor(name) VALUES ('a'), ('b'), ('c')",
    ] {
        raw::execute(sql).run().on(&db).await.unwrap();
    }
    let out: Result<()> = db
        .transaction(async |tx| {
            let g = tx.preventing_writes();
            for sql in [
                "DECLARE st_cur CURSOR FOR SELECT name FROM st_pw_cursor ORDER BY id",
                "MOVE FORWARD 1 IN st_cur",
                "FETCH NEXT FROM st_cur",
                "CLOSE st_cur",
            ] {
                raw::execute(sql)
                    .run()
                    .on(&g)
                    .await
                    .map_or_else(|e| panic!("{sql}: {e:?}"), |_| ());
            }
            let w = raw::execute("INSERT INTO st_pw_cursor(name) VALUES ('d')")
                .run()
                .on(&g)
                .await;
            assert!(matches!(w, Err(Error::ReadOnly { .. })), "{w:?}");
            Ok(())
        })
        .await;
    out.unwrap();
    assert_eq!(Row::query().count().on(&db).await.unwrap(), 3);
}
