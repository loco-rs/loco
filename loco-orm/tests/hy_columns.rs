//! Unit HY (D260): `raw::query(..).columns(db)` names every column of the result in order
//! (Rails `select_all(..).columns`). SQLite always, Postgres when `ORM_PG_URL` is set.

#![allow(clippy::unwrap_used)]

#[path = "w4_support/common.rs"]
mod common;

use loco_orm::raw;

#[tokio::test]
async fn columns_are_named_in_select_order() {
    for db in common::dbs("hy_columns").await {
        raw::execute("CREATE TABLE hy_cols (id integer PRIMARY KEY, name text, rank integer)")
            .run(&db)
            .await
            .unwrap();
        raw::execute("INSERT INTO hy_cols (id, name, rank) VALUES (1, 'a', 2)")
            .run(&db)
            .await
            .unwrap();
        // Several columns, aliased and computed ones among them, in the order written.
        let columns = raw::query::<(i64, String, i64, i64)>(
            "SELECT rank AS position, name, id AS pk, rank + id AS total FROM hy_cols",
        )
        .columns(&db)
        .await
        .unwrap();
        assert_eq!(columns, ["position", "name", "pk", "total"]);
        // `SELECT *` reads the table's own order.
        let star = raw::query::<(i64, String, i64)>("SELECT * FROM hy_cols")
            .columns(&db)
            .await
            .unwrap();
        assert_eq!(star, ["id", "name", "rank"]);
    }
}
