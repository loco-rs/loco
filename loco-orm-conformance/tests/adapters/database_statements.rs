//! `database_statements_test.rb`, the three `deferred(oracle-trace)` rows (D3007): a raw `INSERT`
//! hands back the inserted id (`exec_insert`, `insert`, `create` all return `1` on the empty
//! `accounts` table, as recorded).
use loco_orm::raw;
use loco_orm_conformance::oracle::rails_skipped;
use loco_orm_conformance::prelude::*;

const INSERT: &str = "INSERT INTO accounts (firm_id,credit_limit) VALUES (42,5000)";

async fn inserted_id(cx: &Cx) -> Option<i64> {
    raw::insert(INSERT)
        .returning("id")
        .run()
        .on(cx.db())
        .await
        .unwrap()
}

#[tokio::test]
async fn database_statements__test_exec_insert() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    check("L12", &inserted_id(&cx).await);
}

#[tokio::test]
async fn database_statements__test_insert_should_return_the_inserted_id() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    check("L16", &inserted_id(&cx).await);
}

#[tokio::test]
async fn database_statements__test_create_should_return_the_inserted_id() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    check("L20", &inserted_id(&cx).await);
}

#[tokio::test]
async fn database_statements__test_extract_table_ref_from_insert_sql_with_hyphen_in_table_name() {
    let _cx = Cx::new(&[]).await;
    let sql = "INSERT INTO \"table-with-hyphen\" (column1, column2) VALUES (value1, value2)";
    check("L25", &raw::extract_table_ref_from_insert_sql(sql));
}
