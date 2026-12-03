//! `migration/index_test.rb`.
//!
//! Setup (`index_test.rb:15`): `testings` with `foo`, `bar`, `first_name`,
//! `last_name`, `key` and `administrator`. `connection.index_exists?` is a raw
//! catalog read. loco-orm's `remove_index` takes the index's definition (columns,
//! and the name when it was given one) rather than Rails' `column:` / `name:`.
use crate::catx;
use loco_orm_conformance::mig::Mig;
use loco_orm_conformance::oracle::Dialect;
use loco_orm_conformance::prelude::*;

async fn setup() -> Mig {
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table("testings", |t| {
            t.id();
            t.string("foo").null().limit(100);
            t.string("bar").null().limit(100);
            t.string("first_name").null();
            t.string("last_name").null().limit(100);
            t.string("key").null().limit(100);
            t.boolean("administrator").null();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("setup: {e}"));
    m
}

#[tokio::test]
async fn migration__index__test_add_index() {
    let mut m = setup().await;
    m.apply(|s| {
        s.add_index("testings", "last_name");
    })
    .await
    .unwrap_or_else(|e| panic!("add_index: {e}"));
    check(
        "L238",
        &m.catalog().index_exists("testings", &["last_name"]).await,
    );
    m.apply(|s| {
        s.remove_index("testings", "last_name");
    })
    .await
    .unwrap_or_else(|e| panic!("remove_index: {e}"));
    check(
        "L240",
        &m.catalog().index_exists("testings", &["last_name"]).await,
    );

    // The rest of the Rails test only has to run without raising. `length:` is
    // `.length(column, n)` and `order: { c: :desc }` is `.desc(c)` (D76.4).
    m.apply(|s| {
        s.add_index("testings", ["last_name"])
            .length("last_name", 10);
        s.remove_index("testings", "last_name");
        s.add_index("testings", ["last_name", "first_name"])
            .length("last_name", 10)
            .length("first_name", 10);
        s.remove_index("testings", ["last_name", "first_name"]);
        s.add_index("testings", ["last_name", "first_name"])
            .length("last_name", 10)
            .length("first_name", 20);
        s.remove_index("testings", ["last_name", "first_name"]);
        s.add_index("testings", ["last_name"]).desc("last_name");
        s.remove_index("testings", "last_name");
        s.add_index("testings", ["last_name", "first_name"])
            .desc("last_name");
        s.remove_index("testings", ["last_name", "first_name"]);
        s.add_index("testings", ["last_name", "first_name"])
            .desc("last_name");
        s.remove_index("testings", ["last_name", "first_name"]);
        s.add_index("testings", ["last_name", "first_name"])
            .desc("last_name")
            .desc("first_name");
        s.remove_index("testings", ["last_name", "first_name"]);
    })
    .await
    .unwrap_or_else(|e| panic!("length/order: {e}"));
    m.apply(|s| {
        s.add_index("testings", ["last_name", "first_name"]);
        s.remove_index("testings", ["last_name", "first_name"]);
        s.add_index("testings", "key").unique();
        s.remove_index("testings", "key").unique();
        s.add_index("testings", "key").name("key_idx").unique();
        s.remove_index("testings", "key").name("key_idx").unique();
        s.add_index("testings", ["last_name", "first_name", "administrator"])
            .name("named_admin");
        s.remove_index("testings", ["last_name", "first_name", "administrator"])
            .name("named_admin");
    })
    .await
    .unwrap_or_else(|e| panic!("add/remove_index: {e}"));
}

/// `connection.index_name_length`: loco-orm rejects names over 63 bytes on both
/// dialects (`check_ident`); Rails allows 64 on SQLite (GAPS-PP).
const NAME_LENGTH: usize = 63;

/// `connection.index_name_exists?(testings, name)`.
async fn name_exists(m: &mut Mig, name: &str) -> bool {
    m.catalog()
        .indexes("testings")
        .await
        .iter()
        .any(|i| i.name == name)
}

#[tokio::test]
async fn migration__index__test_add_index_works_with_long_index_names() {
    let mut m = setup().await;
    let name = "x".repeat(NAME_LENGTH);
    let named = name.clone();
    m.apply(move |s| {
        s.add_index("testings", "foo").name(&named);
    })
    .await
    .unwrap_or_else(|e| panic!("add_index: {e}"));
    let exists = name_exists(&mut m, &name).await;
    check("L82", &exists);
}

#[tokio::test]
async fn migration__index__test_add_index_does_not_accept_too_long_index_names() {
    let mut m = setup().await;
    let named = "x".repeat(NAME_LENGTH + 1);
    // The failed step stays in `Mig`'s list, so it goes last.
    let r = m
        .apply(move |s| {
            s.add_index("testings", "foo").name(&named);
        })
        .await;
    // L92 matches Rails' message text, which is not loco-orm's.
    check_err("L89", &r);
}

#[tokio::test]
async fn migration__index__test_add_index_fallback_to_short_name() {
    let mut m = setup().await;
    m.apply(|s| {
        s.add_index(
            "testings",
            ["foo", "bar", "first_name", "last_name", "administrator"],
        );
    })
    .await
    .unwrap_or_else(|e| panic!("add_index: {e}"));
    // Rails falls back to `idx_on_<columns>_<hash>`; loco-orm's default name is its
    // own, so the index is found by its columns.
    let exists = m
        .catalog()
        .index_exists(
            "testings",
            &["foo", "bar", "first_name", "last_name", "administrator"],
        )
        .await;
    check("L122", &exists);
}

#[tokio::test]
async fn migration__index__test_internal_index_with_name_matching_database_limit() {
    // `internal: true` only exempts the name from Rails' own limit check; the name
    // is the database's longest.
    let mut m = setup().await;
    let name = "x".repeat(NAME_LENGTH);
    let named = name.clone();
    m.apply(move |s| {
        s.add_index("testings", "foo").name(&named);
    })
    .await
    .unwrap_or_else(|e| panic!("add_index: {e}"));
    let exists = name_exists(&mut m, &name).await;
    check("L166", &exists);
}

#[tokio::test]
async fn migration__index__test_index_symbol_names() {
    let mut m = setup().await;
    m.apply(|s| {
        s.add_index("testings", "foo").name("symbol_index_name");
    })
    .await
    .unwrap_or_else(|e| panic!("add_index: {e}"));
    let exists = name_exists(&mut m, "symbol_index_name").await;
    check("L172", &exists);
    m.apply(|s| {
        s.remove_index("testings", "foo").name("symbol_index_name");
    })
    .await
    .unwrap_or_else(|e| panic!("remove_index: {e}"));
    let exists = name_exists(&mut m, "symbol_index_name").await;
    check("L175", &exists);
}

#[tokio::test]
async fn migration__index__test_remove_named_index() {
    let mut m = setup().await;
    m.apply(|s| {
        s.add_index("testings", "foo")
            .name("index_testings_on_custom_index_name");
    })
    .await
    .unwrap_or_else(|e| panic!("add_index: {e}"));
    let exists = m.catalog().index_exists("testings", &["foo"]).await;
    check("L222", &exists);
    m.apply(|s| {
        s.remove_index("testings", "foo")
            .name("index_testings_on_custom_index_name");
    })
    .await
    .unwrap_or_else(|e| panic!("remove_index: {e}"));
    let exists = m.catalog().index_exists("testings", &["foo"]).await;
    check("L227", &exists);
}

#[tokio::test]
async fn migration__index__test_add_partial_index() {
    let mut m = setup().await;
    m.apply(|s| {
        s.add_index("testings", "last_name")
            .where_("first_name = 'john doe'");
    })
    .await
    .unwrap_or_else(|e| panic!("add_index: {e}"));
    let exists = m.catalog().index_exists("testings", &["last_name"]).await;
    check("L288", &exists);
    m.apply(|s| {
        s.remove_index("testings", "last_name");
    })
    .await
    .unwrap_or_else(|e| panic!("remove_index: {e}"));
    let exists = m.catalog().index_exists("testings", &["last_name"]).await;
    check("L291", &exists);
}

#[tokio::test]
async fn migration__index__test_add_index_with_nulls_not_distinct_assert_exists_with_same_values() {
    // `NULLS NOT DISTINCT` is PostgreSQL 15 (the row is `postgres` only).
    if !matches!(Dialect::current(), Dialect::Postgres) {
        return;
    }
    let mut m = setup().await;
    m.apply(|s| {
        s.add_index("testings", "last_name").nulls_not_distinct();
    })
    .await
    .unwrap_or_else(|e| panic!("add_index: {e}"));
    let same = catx::nulls_not_distinct(&mut m, "testings", "last_name").await == Some(true);
    check("L328", &same);
}

#[tokio::test]
async fn migration__index__test_add_index_with_nulls_not_distinct_assert_exists_with_different_values(
) {
    if !matches!(Dialect::current(), Dialect::Postgres) {
        return;
    }
    let mut m = setup().await;
    m.apply(|s| {
        s.add_index("testings", "last_name");
    })
    .await
    .unwrap_or_else(|e| panic!("add_index: {e}"));
    let same = catx::nulls_not_distinct(&mut m, "testings", "last_name").await == Some(true);
    check("L335", &same);
}
