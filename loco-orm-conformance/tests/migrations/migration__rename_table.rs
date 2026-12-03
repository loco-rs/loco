//! `migration/rename_table_test.rb`.
//!
//! Setup: the migration helper's `test_models`, plus `url`, minus the timestamps
//! (`rename_table_test.rb:12`).
use loco_orm_conformance::mig::Mig;
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn migration__rename_table__test_rename_table_does_not_rename_custom_named_index() {
    let mut m = Mig::new().await;
    m.test_models().await;
    m.apply(|s| {
        s.add_column("test_models", "url", |c| {
            c.string().null();
        });
        s.remove_column("test_models", "created_at");
        s.remove_column("test_models", "updated_at");
    })
    .await
    .unwrap_or_else(|e| panic!("setup: {e}"));
    m.apply(|s| {
        s.add_index("test_models", "url").name("special_url_idx");
    })
    .await
    .unwrap_or_else(|e| panic!("add_index: {e}"));
    m.apply(|s| s.rename_table("test_models", "octopi"))
        .await
        .unwrap_or_else(|e| panic!("rename_table: {e}"));
    let names: Vec<String> = m
        .catalog()
        .indexes("octopi")
        .await
        .into_iter()
        .map(|i| i.name)
        .collect();
    check("L97", &names);
}

/// `connection.select_value(sql)` for a text column.
async fn select_value(m: &Mig, sql: &str) -> Option<String> {
    loco_orm::raw::query::<(String,)>(sql)
        .first(m.db())
        .await
        .unwrap_or_else(|e| panic!("select_value: {e}"))
        .map(|r| r.0)
}

/// `connection.table_name_length`: 63 on PostgreSQL, 64 on SQLite in Rails.
/// loco-orm rejects identifiers over 63 bytes on both (`check_ident`), so the
/// SQLite runs use 63 (GAPS-PP: SQLite identifier limit).
const fn name_limit() -> usize {
    63
}

/// The migration helper's setup (`rename_table_test.rb:12`): `test_models` with
/// `id` and `url`.
async fn setup() -> Mig {
    let mut m = Mig::new().await;
    m.test_models().await;
    m.apply(|s| {
        s.add_column("test_models", "url", |c| {
            c.string().null();
        });
        s.remove_column("test_models", "created_at");
        s.remove_column("test_models", "updated_at");
    })
    .await
    .unwrap_or_else(|e| panic!("setup: {e}"));
    m
}

#[tokio::test]
async fn migration__rename_table__test_rename_table_should_work_with_reserved_words() {
    let mut m = setup().await;
    // The Rails schema has a `references` table; this scratch database has none.
    m.apply(|s| {
        s.create_table("references", |t| {
            t.id();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create_table: {e}"));
    m.apply(|s| {
        s.rename_table("references", "old_references");
        s.rename_table("test_models", "references");
    })
    .await
    .unwrap_or_else(|e| panic!("rename_table: {e}"));
    m.execute("INSERT INTO \"references\" (id, url) VALUES (123, 'http://rubyonrails.com')")
        .await
        .unwrap_or_else(|e| panic!("insert: {e}"));
    let v = select_value(&m, "SELECT url FROM \"references\" WHERE id=123").await;
    check("L35", &v);
}

#[tokio::test]
async fn migration__rename_table__test_rename_table() {
    let mut m = setup().await;
    m.apply(|s| s.rename_table("test_models", "octopi"))
        .await
        .unwrap_or_else(|e| panic!("rename_table: {e}"));
    m.execute(
        "INSERT INTO octopi (\"id\", \"url\") VALUES (1, 'http://www.foreverflying.com/octopus-black7.jpg')",
    )
    .await
    .unwrap_or_else(|e| panic!("insert: {e}"));
    let v = select_value(&m, "SELECT url FROM octopi WHERE id=1").await;
    check("L48", &v);
}

#[tokio::test]
async fn migration__rename_table__test_rename_table_raises_for_long_table_names() {
    let mut m = setup().await;
    let limit = name_limit();
    // Rails raises first, then renames to the longest allowed name. A failed step
    // stays in `Mig`'s step list, so the allowed rename runs first here and the
    // failing one (from that name to a name one byte too long) runs last.
    let short_name = "a".repeat(limit);
    let target = short_name.clone();
    m.apply(move |s| s.rename_table("test_models", &target))
        .await
        .unwrap_or_else(|e| panic!("rename_table: {e}"));
    let exists = m.catalog().table_exists(&short_name).await;
    check("L62", &exists);
    let long_name = "a".repeat(limit + 1);
    let r = m
        .apply(move |s| s.rename_table(&short_name, &long_name))
        .await;
    // L59 compares Rails' message text, which is not loco-orm's.
    check_err("L56", &r);
}

#[tokio::test]
async fn migration__rename_table__test_rename_table_with_an_index() {
    let mut m = setup().await;
    m.apply(|s| {
        s.add_index("test_models", "url");
    })
    .await
    .unwrap_or_else(|e| panic!("add_index: {e}"));
    m.apply(|s| s.rename_table("test_models", "octopi"))
        .await
        .unwrap_or_else(|e| panic!("rename_table: {e}"));
    m.execute(
        "INSERT INTO octopi (\"id\", \"url\") VALUES (1, 'http://www.foreverflying.com/octopus-black7.jpg')",
    )
    .await
    .unwrap_or_else(|e| panic!("insert: {e}"));
    let v = select_value(&m, "SELECT url FROM octopi WHERE id=1").await;
    check("L74", &v);
    let index = m.catalog().indexes("octopi").await.into_iter().next();
    check("L76", &index.map(|i| i.columns));
    // L77 (`index_octopi_on_url`) is Rails' naming; loco-orm names the index
    // `idx_<table>_<columns>`.
}

#[tokio::test]
async fn migration__rename_table__test_rename_table_with_long_table_name_and_index() {
    let mut m = setup().await;
    let long_name = "a".repeat(name_limit());
    m.apply(|s| {
        s.add_index("test_models", "url");
    })
    .await
    .unwrap_or_else(|e| panic!("add_index: {e}"));
    let target = long_name.clone();
    m.apply(move |s| s.rename_table("test_models", &target))
        .await
        .unwrap_or_else(|e| panic!("rename_table: {e}"));
    let index = m.catalog().indexes(&long_name).await.into_iter().next();
    check("L87", &index.map(|i| i.columns));
}
