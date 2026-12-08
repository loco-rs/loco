//! `migration/index_test.rb`.
//!
//! Setup (`index_test.rb:15`): `testings` with `foo`, `bar`, `first_name`,
//! `last_name`, `key` and `administrator`. `connection.index_exists?` is a raw
//! catalog read. loco-orm's `remove_index` takes the index's definition (columns,
//! and the name when it was given one) rather than Rails' `column:` / `name:`.
use crate::catx;
use loco_orm_conformance::mig::{self, Mig};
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

/// `connection.index_name_length`: 63 on PostgreSQL, 64 on SQLite.
fn name_length(m: &Mig) -> usize {
    loco_orm::migrate::identifier_limit(m.db().dialect())
}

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
    // Rails ran this test, but `assert index_name_exists?` is recorded as the `IndexDefinition` object, opaque: the oracle holds no value to
    // compare, so every check was a skip (D242). It stays a gap until the recorder keeps a value.
    if loco_orm_conformance::oracle::known_gap(loco_orm_conformance::oracle::Dialect::Sqlite, "oracle-opaque-value")
        || loco_orm_conformance::oracle::known_gap(loco_orm_conformance::oracle::Dialect::Postgres, "oracle-opaque-value")
    {
        return;
    }
    unreachable!("known gap: oracle-opaque-value");
}

#[tokio::test]
async fn migration__index__test_add_index_does_not_accept_too_long_index_names() {
    let mut m = setup().await;
    let named = "x".repeat(name_length(&m) + 1);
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
    // Rails ran this test, but `assert index_name_exists?` is recorded as the `IndexDefinition` object, opaque (its truthiness is lost): the oracle holds no value to
    // compare, so every check was a skip (D242). It stays a gap until the recorder keeps a value.
    if loco_orm_conformance::oracle::known_gap(loco_orm_conformance::oracle::Dialect::Sqlite, "oracle-opaque-value")
        || loco_orm_conformance::oracle::known_gap(loco_orm_conformance::oracle::Dialect::Postgres, "oracle-opaque-value")
    {
        return;
    }
    unreachable!("known gap: oracle-opaque-value");
}

#[tokio::test]
async fn migration__index__test_internal_index_with_name_matching_database_limit() {
    // Rails ran this test, but `assert index_name_exists?` is recorded as the `IndexDefinition` object, opaque: the oracle holds no value to
    // compare, so every check was a skip (D242). It stays a gap until the recorder keeps a value.
    if loco_orm_conformance::oracle::known_gap(loco_orm_conformance::oracle::Dialect::Sqlite, "oracle-opaque-value")
        || loco_orm_conformance::oracle::known_gap(loco_orm_conformance::oracle::Dialect::Postgres, "oracle-opaque-value")
    {
        return;
    }
    unreachable!("known gap: oracle-opaque-value");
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
    if rails_skipped() {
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
    if rails_skipped() {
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

#[tokio::test]
async fn migration__index__test_remove_nonexistent_index() {
    let mut m = setup().await;
    let r = m
        .apply(|s| {
            s.remove_index("testings", "no_such_index");
        })
        .await;
    check_err("L76", &r);
}

// ---- `index_exists?` (D120): `db.schema().indexes(..)` -------------------------------

use loco_orm_conformance::ar::assoc::s2::index_exists;

#[tokio::test]
async fn migration__index__test_index_exists() {
    let mut m = setup().await;
    m.apply(|s| {
        s.add_index("testings", "foo");
    })
    .await
    .unwrap_or_else(|e| panic!("add_index: {e}"));
    check(
        "L181",
        &index_exists(m.db(), "testings", &["foo"], None, None).await,
    );
    check(
        "L182",
        &index_exists(m.db(), "testings", &["bar"], None, None).await,
    );
}

#[tokio::test]
async fn migration__index__test_index_exists_on_multiple_columns() {
    let mut m = setup().await;
    m.apply(|s| {
        s.add_index("testings", ["foo", "bar"]);
    })
    .await
    .unwrap_or_else(|e| panic!("add_index: {e}"));
    check(
        "L188",
        &index_exists(m.db(), "testings", &["foo", "bar"], None, None).await,
    );
}

#[tokio::test]
async fn migration__index__test_index_exists_with_custom_name_checks_columns() {
    let mut m = setup().await;
    m.apply(|s| {
        s.add_index("testings", ["foo", "bar"]).name("my_index");
    })
    .await
    .unwrap_or_else(|e| panic!("add_index: {e}"));
    let db = m.db();
    check(
        "L193",
        &index_exists(db, "testings", &["foo", "bar"], Some("my_index"), None).await,
    );
    check(
        "L194",
        &index_exists(db, "testings", &[], Some("my_index"), None).await,
    );
    check(
        "L195",
        &index_exists(db, "testings", &[], Some("my_index"), None).await,
    );
    check(
        "L196",
        &index_exists(db, "testings", &["foo"], Some("my_index"), None).await,
    );
}

#[tokio::test]
async fn migration__index__test_unique_index_exists() {
    let mut m = setup().await;
    m.apply(|s| {
        s.add_index("testings", "foo").unique();
    })
    .await
    .unwrap_or_else(|e| panic!("add_index: {e}"));
    check(
        "L208",
        &index_exists(m.db(), "testings", &["foo"], None, Some(true)).await,
    );
}

#[tokio::test]
async fn migration__index__test_named_index_exists() {
    let mut m = setup().await;
    m.apply(|s| {
        s.add_index("testings", "foo").name("custom_index_name");
    })
    .await
    .unwrap_or_else(|e| panic!("add_index: {e}"));
    let db = m.db();
    check(
        "L214",
        &index_exists(db, "testings", &["foo"], None, None).await,
    );
    check(
        "L215",
        &index_exists(db, "testings", &["foo"], Some("custom_index_name"), None).await,
    );
    check(
        "L216",
        &index_exists(db, "testings", &["foo"], Some("other_index_name"), None).await,
    );
}

// ---- `if_not_exists` / `if_exists` (D229) ------------------------------------------------

/// `connection.index_name_exists?(table, name)`.
async fn index_named(m: &Mig, name: &str) -> bool {
    index_exists(m.db(), "testings", &[], Some(name), None).await
}

#[tokio::test]
async fn migration__index__test_add_index_which_already_exists_does_not_raise_error_with_option() {
    let mut m = setup().await;
    m.apply(|s| {
        s.add_index("testings", "foo");
    })
    .await
    .unwrap_or_else(|e| panic!("add_index: {e}"));
    m.apply(|s| {
        s.add_index("testings", "foo").if_not_exists();
    })
    .await
    .unwrap_or_else(|e| panic!("add_index if_not_exists: {e}"));
    let there = index_named(&m, "index_testings_on_foo").await;
    check("L101", &mig::returned(there, mig::created(m.dialect())));
    check("L105", &there);
}

#[tokio::test]
async fn migration__index__test_add_index_with_if_not_exists_matches_exact_index() {
    let mut m = setup().await;
    m.apply(|s| {
        s.add_index("testings", ["foo", "bar"])
            .name("index_testings_on_foo_bar");
    })
    .await
    .unwrap_or_else(|e| panic!("add_index: {e}"));
    check("L111", &index_named(&m, "index_testings_on_foo_bar").await);
    // The unique index has another (default) name, so it is not the one there.
    m.apply(|s| {
        s.add_index("testings", ["foo", "bar"])
            .unique()
            .if_not_exists();
    })
    .await
    .unwrap_or_else(|e| panic!("add_index if_not_exists: {e}"));
    let there = index_named(&m, "index_testings_on_foo_and_bar").await;
    check("L113", &mig::returned(there, mig::created(m.dialect())));
    check("L117", &there);
}

#[tokio::test]
async fn migration__index__test_remove_index_which_does_not_exist_doesnt_raise_with_option() {
    let mut m = setup().await;
    m.apply(|s| {
        s.add_index("testings", "foo");
    })
    .await
    .unwrap_or_else(|e| panic!("add_index: {e}"));
    m.apply(|s| {
        s.remove_index("testings", "foo");
    })
    .await
    .unwrap_or_else(|e| panic!("remove_index: {e}"));
    let r = m
        .apply(|s| {
            s.remove_index("testings", "foo");
        })
        .await;
    check_err("L130", &r);
    m.apply(|s| {
        s.remove_index("testings", "foo").if_exists();
    })
    .await
    .unwrap_or_else(|e| panic!("remove_index if_exists: {e}"));
    let gone = !index_named(&m, "index_testings_on_foo").await;
    check("L134", &mig::returned(gone, serde_json::Value::Null));
}

#[tokio::test]
async fn migration__index__test_remove_index_with_name_which_does_not_exist_doesnt_raise_with_option(
) {
    let mut m = setup().await;
    m.apply(|s| {
        s.add_index("testings", ["foo"]).name("foo");
    })
    .await
    .unwrap_or_else(|e| panic!("add_index: {e}"));
    check(
        "L142",
        &index_exists(m.db(), "testings", &["foo"], Some("foo"), None).await,
    );
    m.apply(|s| {
        s.remove_index("testings", ["foo"]).name("foo").if_exists();
    })
    .await
    .unwrap_or_else(|e| panic!("remove_index if_exists: {e}"));
    check(
        "L146",
        &index_exists(m.db(), "testings", &["foo"], Some("foo"), None).await,
    );
}

#[tokio::test]
async fn migration__index__test_remove_index_with_column_array_which_does_not_exist_doesnt_raise_with_option(
) {
    let mut m = setup().await;
    m.apply(|s| {
        s.add_index("testings", ["foo"]).name("foo");
    })
    .await
    .unwrap_or_else(|e| panic!("add_index: {e}"));
    check(
        "L152",
        &index_exists(m.db(), "testings", &["foo"], Some("foo"), None).await,
    );
    // No index is on `foo, bar`: nothing to remove.
    m.apply(|s| {
        s.remove_index("testings", ["foo", "bar"]).if_exists();
    })
    .await
    .unwrap_or_else(|e| panic!("remove_index if_exists: {e}"));
    let kept = index_exists(m.db(), "testings", &["foo"], Some("foo"), None).await;
    check("L154", &mig::returned(kept, serde_json::Value::Null));
    check("L158", &kept);
    check(
        "L159",
        &index_exists(m.db(), "testings", &["foo", "bar"], Some("foo"), None).await,
    );
}
