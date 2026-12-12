//! `adapters/postgresql/datatype_test.rb` (D2730): the `column.type` of interval, oid, `name` and `"char"` columns.
use loco_orm_conformance::mig::Mig;
use loco_orm_conformance::oracle::rails_skipped;
use loco_orm_conformance::prelude::*;
use serde_json::json;

/// `column.type` as the Rails symbol.
fn sym(column: &loco_orm::reflect::DbColumn) -> serde_json::Value {
    json!({ "__sym": column.rails_type() })
}

async fn column_of(m: &Mig, table: &str, name: &str) -> loco_orm::reflect::DbColumn {
    m.db()
        .schema()
        .columns(table)
        .await
        .unwrap_or_else(|e| panic!("columns {table}: {e}"))
        .into_iter()
        .find(|c| c.name == name)
        .unwrap_or_else(|| panic!("no column {name}"))
}

async fn with_table(m: &Mig, table: &str, definition: &str) {
    m.execute(&format!("DROP TABLE IF EXISTS {table}"))
        .await
        .unwrap();
    m.execute(&format!("CREATE TABLE {table}({definition})"))
        .await
        .unwrap_or_else(|e| panic!("create {table}: {e}"));
}

#[tokio::test]
async fn adapters__postgresql__datatype__test_data_type_of_time_types() {
    if rails_skipped() {
        return;
    }
    let m = Mig::new().await;
    with_table(
        &m,
        "postgresql_times",
        "id serial primary key, time_interval interval, scaled_time_interval interval(6)",
    )
    .await;
    check(
        "L34",
        &sym(&column_of(&m, "postgresql_times", "time_interval").await),
    );
    check(
        "L35",
        &sym(&column_of(&m, "postgresql_times", "scaled_time_interval").await),
    );
    m.execute("DROP TABLE postgresql_times").await.unwrap();
}

#[tokio::test]
async fn adapters__postgresql__datatype__test_data_type_of_oid_types() {
    if rails_skipped() {
        return;
    }
    let m = Mig::new().await;
    with_table(&m, "postgresql_oids", "id serial primary key, obj_id oid").await;
    check(
        "L39",
        &sym(&column_of(&m, "postgresql_oids", "obj_id").await),
    );
    m.execute("DROP TABLE postgresql_oids").await.unwrap();
}

#[tokio::test]
async fn adapters__postgresql__datatype__test_name_column_type() {
    if rails_skipped() {
        return;
    }
    let m = Mig::new().await;
    with_table(&m, "ex_name", "data name").await;
    check("L84", &sym(&column_of(&m, "ex_name", "data").await));
    m.execute("DROP TABLE ex_name").await.unwrap();
}

#[tokio::test]
async fn adapters__postgresql__datatype__test_char_column_type() {
    if rails_skipped() {
        return;
    }
    let m = Mig::new().await;
    with_table(&m, "ex_char", r#"data "char""#).await;
    check("L91", &sym(&column_of(&m, "ex_char", "data").await));
    m.execute("DROP TABLE ex_char").await.unwrap();
}
