//! `migration/change_schema_test.rb`.
//!
//! Each test changes the schema of a scratch database (`mig::Mig`); Rails'
//! `connection.columns(:testings)` is the raw catalog read in `catalog.rs`.
//! loco-orm columns are NOT NULL unless `.null()` (Rails' are nullable), and
//! `create_table` adds no implicit `id` (§10.2): the ports spell out both.
use loco_orm_conformance::catalog::Column;
use loco_orm_conformance::mig::Mig;
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn migration__change_schema__test_create_table_adds_id() {
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table("testings", |t| {
            t.id();
            t.string("foo").null();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create_table: {e}"));
    let names = m.catalog().column_names("testings").await;
    check("L40", &names);
}

#[tokio::test]
async fn migration__change_schema__test_create_table_with_defaults() {
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table("testings", |t| {
            t.id();
            t.string("one").null().default("hello");
            t.boolean("two").null().default(true);
            t.boolean("three").null().default(false);
            t.integer("four").null().default(1);
            t.text("five").null().default("hello");
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create_table: {e}"));
    let columns = m.catalog().columns("testings").await;
    let find = |name: &str| columns.iter().find(|c| c.name == name);
    check("L72", &find("one").and_then(|c| c.default.clone()));
    // `two.fetch_cast_type(connection).deserialize(two.default)`
    check("L73", &find("two").and_then(Column::default_bool));
    check("L74", &find("three").and_then(Column::default_bool));
    check("L75", &find("four").and_then(|c| c.default.clone()));
    check("L76", &find("five").and_then(|c| c.default.clone()));
}

#[tokio::test]
async fn migration__change_schema__test_add_column_not_null_with_default() {
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table("testings", |t| {
            t.id();
            t.string("foo").null();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create_table: {e}"));
    m.execute("insert into testings (id, foo) values (1, 'hello')")
        .await
        .unwrap_or_else(|e| panic!("insert: {e}"));
    // L258 `assert_nothing_raised` records add_column's return value, which has
    // no loco-orm counterpart; the add must simply succeed.
    m.apply(|s| {
        s.add_column("testings", "bar", |c| {
            c.string().default("default");
        });
    })
    .await
    .unwrap_or_else(|e| panic!("add_column: {e}"));
    let r = m
        .execute("insert into testings (id, foo, bar) values (2, 'hello', NULL)")
        .await;
    check_err("L262", &r);
}

#[tokio::test]
async fn migration__change_schema__test_change_column_null() {
    let mut m = Mig::new().await;
    // `testing_table_with_only_foo_attribute`: `create_table :testings, id: false`.
    m.apply(|s| {
        s.create_table("testings", |t| {
            t.string("foo").null();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create_table: {e}"));
    m.apply(|s| {
        s.change_null("testings", "foo", false);
    })
    .await
    .unwrap_or_else(|e| panic!("migrate(:up): {e}"));
    let foo = m.catalog().column("testings", "foo").await;
    check("L406", &foo.map(|c| c.null));
    m.revert_last()
        .await
        .unwrap_or_else(|e| panic!("migrate(:down): {e}"));
    let foo = m.catalog().column("testings", "foo").await;
    check("L408", &foo.map(|c| c.null));
}
