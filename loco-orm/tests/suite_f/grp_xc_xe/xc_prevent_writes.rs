//! Deferred audit XC (D1834), prevent-writes: Rails
//! `postgresql_adapter_prevent_writes_test#test_doesnt_error_when_a_read_query_with_cursors_is_called_while_preventing_writes`
//! (DECLARE / FETCH / MOVE / CLOSE inside a transaction under the guard), plus the Rails
//! "Write query attempted while in readonly mode" refusal for the write that follows the cursor.
//! Postgres only (`ORM_PG_URL`); a cursor needs a transaction.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::prelude::*;
use loco_orm::raw;

#[tokio::test]
async fn postgres_cursor_statements_pass_the_guard_but_a_write_does_not() {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("ORM_PG_URL is not set; the Postgres run is skipped");
        return;
    };
    let db = Db::connect(&url).await.unwrap();
    raw::execute("DROP TABLE IF EXISTS xc_pw_ex")
        .run()
        .on(&db)
        .await
        .unwrap();
    raw::execute(
        "CREATE TABLE xc_pw_ex (id serial primary key, number integer, data varchar(255))",
    )
    .run()
    .on(&db)
    .await
    .unwrap();
    raw::execute("INSERT INTO xc_pw_ex (data) VALUES ('a'), ('b')")
        .run()
        .on(&db)
        .await
        .unwrap();

    let out: Result<()> = db
        .transaction(async |tx| {
            let g = tx.preventing_writes();
            for sql in [
                "DECLARE cur_ex CURSOR FOR SELECT * FROM xc_pw_ex ORDER BY id",
                "FETCH cur_ex",
                "MOVE cur_ex",
                "CLOSE cur_ex",
            ] {
                raw::execute(sql).run().on(&g).await?;
            }
            // The write after the cursor is still refused, and never reaches the database.
            let refused = raw::execute("INSERT INTO xc_pw_ex (data) VALUES ('c')")
                .run()
                .on(&g)
                .await;
            assert!(
                matches!(refused, Err(Error::ReadOnly { .. })),
                "{refused:?}"
            );
            Ok(())
        })
        .await;
    out.unwrap();

    // FETCH really returns rows through the guard (not just "does not error").
    let rows: Result<Vec<(i32,)>> = db
        .transaction(async |tx| {
            let g = tx.preventing_writes();
            raw::execute("DECLARE cur2 CURSOR FOR SELECT id FROM xc_pw_ex ORDER BY id")
                .run()
                .on(&g)
                .await?;
            raw::query::<(i32,)>("FETCH ALL FROM cur2")
                .all()
                .on(&g)
                .await
        })
        .await;
    assert_eq!(rows.unwrap().len(), 2);
    let (n,): (i64,) = raw::query("SELECT count(*) FROM xc_pw_ex")
        .one()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(n, 2, "nothing was inserted");
    raw::execute("DROP TABLE xc_pw_ex")
        .run()
        .on(&db)
        .await
        .unwrap();
}
