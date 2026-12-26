//! `adapters/postgresql/postgresql_adapter_prevent_writes_test.rb` (unit XE, D2400). The
//! `ex` table is made and dropped by each test (Rails' `with_example_table`); a
//! `while_preventing_writes` block is a `db.preventing_writes()` guard.
use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm_conformance::prelude::*;

const P: &str = "adapters__postgresql__postgresql_adapter_prevent_writes__";

async fn with_ex<F, Fut>(db: &Db, body: F)
where
    F: FnOnce() -> Fut,
    Fut: std::future::Future<Output = ()>,
{
    raw::execute("DROP TABLE IF EXISTS ex")
        .run()
        .on(db)
        .await
        .unwrap();
    raw::execute(
        "CREATE TABLE ex (id serial primary key, number integer, data character varying(255))",
    )
    .run()
    .on(db)
    .await
    .unwrap();
    body().await;
    raw::execute("DROP TABLE IF EXISTS ex")
        .run()
        .on(db)
        .await
        .unwrap();
}

async fn insert(db: &Db) {
    raw::execute("INSERT INTO ex (data) VALUES ('138853948594')")
        .run()
        .on(db)
        .await
        .unwrap();
}

async fn count(db: &Db, sql: &str) -> i64 {
    let g = db.preventing_writes();
    let rows = raw::select_all(sql)
        .run()
        .on(&g)
        .await
        .unwrap()
        .to_a()
        .len();
    i64::try_from(rows).unwrap()
}

#[tokio::test]
async fn adapters__postgresql__postgresql_adapter_prevent_writes__test_errors_when_an_insert_query_is_called_while_preventing_writes(
) {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let db = cx.db();
    with_ex(db, || async {
        let g = db.preventing_writes();
        check_err(
            "L20",
            &raw::execute("INSERT INTO ex (data) VALUES ('138853948594')")
                .run()
                .on(&g)
                .await,
        );
    })
    .await;
}

#[tokio::test]
async fn adapters__postgresql__postgresql_adapter_prevent_writes__test_errors_when_an_update_query_is_called_while_preventing_writes(
) {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let db = cx.db();
    with_ex(db, || async {
        insert(db).await;
        let g = db.preventing_writes();
        check_err(
            "L32",
            &raw::execute("UPDATE ex SET data = '9989' WHERE data = '138853948594'")
                .run()
                .on(&g)
                .await,
        );
    })
    .await;
}

#[tokio::test]
async fn adapters__postgresql__postgresql_adapter_prevent_writes__test_errors_when_a_delete_query_is_called_while_preventing_writes(
) {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let db = cx.db();
    with_ex(db, || async {
        insert(db).await;
        let g = db.preventing_writes();
        check_err(
            "L44",
            &raw::execute("DELETE FROM ex where data = '138853948594'")
                .run()
                .on(&g)
                .await,
        );
    })
    .await;
}

#[tokio::test]
async fn adapters__postgresql__postgresql_adapter_prevent_writes__test_doesnt_error_when_a_select_query_is_called_while_preventing_writes(
) {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let db = cx.db();
    with_ex(db, || async {
        insert(db).await;
        check(
            "L56",
            &count(db, "SELECT * FROM ex WHERE data = '138853948594'").await,
        );
    })
    .await;
}

#[tokio::test]
async fn adapters__postgresql__postgresql_adapter_prevent_writes__test_doesnt_error_when_a_show_query_is_called_while_preventing_writes(
) {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    check("L63", &count(cx.db(), "SHOW TIME ZONE").await);
}

#[tokio::test]
async fn adapters__postgresql__postgresql_adapter_prevent_writes__test_doesnt_error_when_a_set_query_is_called_while_preventing_writes(
) {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let g = cx.db().preventing_writes();
    let rows = raw::select_all("SET standard_conforming_strings = on")
        .run()
        .on(&g)
        .await
        .map(|r| r.to_a());
    check("L69", &rows);
}

#[tokio::test]
async fn adapters__postgresql__postgresql_adapter_prevent_writes__test_doesnt_error_when_a_read_query_with_leading_chars_is_called_while_preventing_writes(
) {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let db = cx.db();
    with_ex(db, || async {
        insert(db).await;
        check(
            "L78",
            &count(
                db,
                "/*action:index*/(\n( SELECT * FROM ex WHERE data = '138853948594' ) )",
            )
            .await,
        );
    })
    .await;
}

#[tokio::test]
async fn adapters__postgresql__postgresql_adapter_prevent_writes__test_doesnt_error_when_a_read_query_with_cursors_is_called_while_preventing_writes(
) {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let db = cx.db();
    with_ex(db, || async {
        let out: loco_orm::Result<Vec<Vec<raw::ResultRow>>> = db
            .transaction(async |tx| {
                let g = tx.preventing_writes();
                let mut all = Vec::new();
                for sql in [
                    "DECLARE cur_ex CURSOR FOR SELECT * FROM ex",
                    "FETCH cur_ex",
                    "MOVE cur_ex",
                    "CLOSE cur_ex",
                ] {
                    all.push(raw::select_all(sql).run().on(&g).await?.to_a());
                }
                Ok(all)
            })
            .await;
        match out {
            Ok(all) => {
                for (line, rows) in ["L87", "L88", "L89", "L90"].into_iter().zip(&all) {
                    check(line, rows);
                }
            }
            Err(e) => panic!("cursor statements through the guard: {e}"),
        }
    })
    .await;
}
