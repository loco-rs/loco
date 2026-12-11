//! `connection_adapters/schema_cache_test.rb`, the lookup rows (D2717): primary keys, columns, indexes and data
//! sources of `courses` / a missing table, and `columns_hash?`. Rails' `BoundSchemaReflection` is the pool's
//! [`Db`] cache here (`Db::columns_hash`, `Db::columns_hash_cached`, [`Reflect`]).
use loco_orm::reflect::Reflect;
use loco_orm_conformance::oracle::check_err;
use loco_orm_conformance::prelude::*;

async fn first_pk(db: &Db, table: &str) -> Option<String> {
    Reflect::schema(db)
        .primary_key(table)
        .await
        .unwrap()
        .into_iter()
        .next()
}

#[tokio::test]
async fn connection_adapters__schema_cache__test_primary_key_for_existent_table() {
    let cx = Cx::new(&[]).await;
    check("L206", &first_pk(cx.db(), "courses").await);
}

#[tokio::test]
async fn connection_adapters__schema_cache__test_primary_key_for_non_existent_table() {
    let cx = Cx::new(&[]).await;
    check("L210", &first_pk(cx.db(), "omgponies").await);
}

#[tokio::test]
async fn connection_adapters__schema_cache__test_columns_for_existent_table() {
    let cx = Cx::new(&[]).await;
    check(
        "L214",
        &cx.db().columns_hash("courses").await.unwrap().len(),
    );
}

#[tokio::test]
async fn connection_adapters__schema_cache__test_columns_for_non_existent_table() {
    let cx = Cx::new(&[]).await;
    check_err("L218", &cx.db().columns_hash("omgponies").await);
}

#[tokio::test]
async fn connection_adapters__schema_cache__test_columns_hash_for_existent_table() {
    let cx = Cx::new(&[]).await;
    check(
        "L224",
        &cx.db().columns_hash("courses").await.unwrap().len(),
    );
}

#[tokio::test]
async fn connection_adapters__schema_cache__test_columns_hash_for_non_existent_table() {
    let cx = Cx::new(&[]).await;
    check_err("L228", &cx.db().columns_hash("omgponies").await);
}

#[tokio::test]
async fn connection_adapters__schema_cache__test_indexes_for_existent_table() {
    let cx = Cx::new(&[]).await;
    check(
        "L234",
        &Reflect::schema(cx.db())
            .indexes("courses")
            .await
            .unwrap()
            .len(),
    );
}

#[tokio::test]
async fn connection_adapters__schema_cache__test_indexes_for_non_existent_table() {
    let cx = Cx::new(&[]).await;
    let names: Vec<String> = Reflect::schema(cx.db())
        .indexes("omgponies")
        .await
        .unwrap_or_default()
        .into_iter()
        .map(|i| i.name)
        .collect();
    check("L238", &names);
}

#[tokio::test]
async fn connection_adapters__schema_cache__test_data_source_exist() {
    let cx = Cx::new(&[]).await;
    let schema = Reflect::schema(cx.db());
    check("L387", &schema.data_source_exists("courses").await.unwrap());
    check("L388", &schema.data_source_exists("foo").await.unwrap());
}

#[tokio::test]
async fn connection_adapters__schema_cache__test_columns_hash_is_populated_by_columns_hash() {
    let cx = Cx::new(&[]).await;
    check("L402", &cx.db().columns_hash_cached("courses"));
    cx.db().columns_hash("courses").await.unwrap();
    check("L406", &cx.db().columns_hash_cached("courses"));
}

#[tokio::test]
async fn connection_adapters__schema_cache__test_columns_hash_is_not_populated_by_data_source_exists(
) {
    let cx = Cx::new(&[]).await;
    check("L410", &cx.db().columns_hash_cached("courses"));
    Reflect::schema(cx.db())
        .data_source_exists("courses")
        .await
        .unwrap();
    check("L414", &cx.db().columns_hash_cached("courses"));
}
