//! `adapter_test.rb`, the schema-reading rows (D2718): `tables`, `data_sources`, `table_exists?`,
//! `data_source_exists?` and `indexes` through [`Reflect`], Rails' `connection` reflection methods.
use loco_orm::raw;
use loco_orm::reflect::Reflect;
use loco_orm_conformance::oracle::check_match;
use loco_orm_conformance::prelude::*;

fn lines(names: &[String]) -> String {
    names.join("\n")
}

#[tokio::test]
async fn adapter__test_tables() {
    let cx = Cx::new(&[]).await;
    let text = lines(&Reflect::schema(cx.db()).tables().await.unwrap());
    check_match("L62", &text, r"^accounts$");
    check_match("L63", &text, r"^authors$");
    check_match("L64", &text, r"^tasks$");
    check_match("L65", &text, r"^topics$");
}

#[tokio::test]
async fn adapter__test_data_sources() {
    let cx = Cx::new(&[]).await;
    let text = lines(&Reflect::schema(cx.db()).data_sources().await.unwrap());
    check_match("L78", &text, r"^accounts$");
    check_match("L79", &text, r"^authors$");
    check_match("L80", &text, r"^tasks$");
    check_match("L81", &text, r"^topics$");
}

/// `table_exists?(name)`; Rails answers `nil` for a `nil` name.
async fn table_exists(db: &Db, name: Option<&str>) -> Option<bool> {
    match name {
        Some(n) => Some(Reflect::schema(db).table_exists(n).await.unwrap()),
        None => None,
    }
}

async fn data_source_exists(db: &Db, name: Option<&str>) -> Option<bool> {
    match name {
        Some(n) => Some(Reflect::schema(db).data_source_exists(n).await.unwrap()),
        None => None,
    }
}

#[tokio::test]
async fn adapter__test_table_exists() {
    let cx = Cx::new(&[]).await;
    let db = cx.db();
    check("L69", &table_exists(db, Some("accounts")).await);
    check("L70", &table_exists(db, Some("accounts")).await);
    check("L71", &table_exists(db, Some("nonexistingtable")).await);
    check("L72", &table_exists(db, Some("'")).await);
    check("L73", &table_exists(db, None).await);
}

#[tokio::test]
async fn adapter__test_data_source_exists() {
    let cx = Cx::new(&[]).await;
    let db = cx.db();
    check("L85", &data_source_exists(db, Some("accounts")).await);
    check("L86", &data_source_exists(db, Some("accounts")).await);
    check(
        "L87",
        &data_source_exists(db, Some("nonexistingtable")).await,
    );
    check("L88", &data_source_exists(db, Some("'")).await);
    check("L89", &data_source_exists(db, None).await);
}

#[tokio::test]
async fn adapter__test_indexes() {
    let cx = Cx::new(&["accounts"]).await;
    let db = cx.db();
    let schema = Reflect::schema(db);
    let before: Vec<String> = schema
        .indexes("accounts")
        .await
        .unwrap()
        .into_iter()
        .map(|i| i.name)
        .collect();
    check("L96", &before);
    raw::execute("CREATE INDEX accounts_idx ON accounts (firm_id)")
        .run()
        .on(db)
        .await
        .unwrap();
    let indexes = schema.indexes("accounts").await.unwrap();
    raw::execute("DROP INDEX accounts_idx")
        .run()
        .on(db)
        .await
        .unwrap();
    let first = indexes.first().unwrap();
    check("L100", &first.table);
    check("L101", &first.name);
    check("L102", &first.unique);
    check("L103", &first.columns);
}

#[tokio::test]
async fn adapter__test_returns_empty_indexes_for_non_existing_table() {
    let cx = Cx::new(&[]).await;
    let names: Vec<String> = Reflect::schema(cx.db())
        .indexes("nonexistingtable")
        .await
        .unwrap_or_default()
        .into_iter()
        .map(|i| i.name)
        .collect();
    check("L109", &names);
}
