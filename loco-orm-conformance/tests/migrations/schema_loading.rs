//! `schema_loading_test.rb`: what a model reads of its table's schema, and when.
//!
//! Rails counts the calls of `load_schema!`, a method of the model class. A loco-orm model has its columns at compile
//! time; what it reads of the database is the column defaults (the first `unsaved` record of a table) and, when asked,
//! the columns, both kept in the pool's schema cache.
use loco_orm::query_assertions::check_queries_count;
use loco_orm::NewRow;
use loco_orm_conformance::mig::Mig;
use loco_orm_conformance::oracle::{check_held, unchecked};
use loco_orm_conformance::prelude::*;
use loco_orm_conformance::schema::t::Task;

/// `klass.load_schema`: the table's columns, and the defaults a new record takes.
async fn load_schema(db: &loco_orm::Db) -> usize {
    let columns = db.columns_hash("tasks").await.unwrap();
    Task::new().unsaved(db).await.unwrap();
    columns.len()
}

#[tokio::test]
async fn schema_loading__test_schema_loading_doesnt_query_when_schema_cache_is_loaded() {
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table("tasks", |t| {
            t.id();
            t.datetime("starting");
            t.datetime("ending");
        });
    })
    .await
    .unwrap();
    let db = m.db();
    // An empty cache asks the database: the block below is one that can send something.
    let (read, empty) = check_queries_count(Some(0), true, load_schema(db))
        .on(db)
        .await;
    // `schema_cache.load!; schema_cache.add("tasks")`, then the class forgets what it knew.
    let dump = db.dump_schema_cache().await.unwrap();
    db.clear_schema_cache();
    db.load_schema_cache(&dump).await.unwrap();
    let (loaded, none) = check_queries_count(Some(0), true, load_schema(db))
        .on(db)
        .await;
    check_held(
        "L68",
        &["assert_no_queries"],
        empty.is_err() && none.is_ok() && read == 3 && loaded == 3,
    );
    unchecked(
        "L71",
        &["assert_equal"],
        "how many times `load_schema!`, a method Rails' test overrides, ran for the class",
    );
}
