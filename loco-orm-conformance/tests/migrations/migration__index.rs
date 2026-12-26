//! `migration/index_test.rb`.
//!
//! Setup (`index_test.rb:15`): `testings` with `foo`, `bar`, `first_name`,
//! `last_name`, `key` and `administrator`. `connection.index_exists?` is a raw
//! catalog read. loco-orm's `remove_index` takes the index's definition (columns,
//! and the name when it was given one) rather than Rails' `column:` / `name:`.
use crate::catx;
use loco_orm_conformance::mig::{self, Mig};
use loco_orm_conformance::oracle::{check_holds, check_passes, Dialect};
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
    if known_gap(Dialect::Sqlite, "remove-index-by-name")
        || known_gap(Dialect::Postgres, "remove-index-by-name")
    {
        return;
    }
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
        // `remove_index("testings", name: ..)` gives no column, and the string
        // "last_name_and_first_name" is a column whose index has the same name.
        s.add_index("testings", ["last_name", "first_name"]);
        s.remove_index("testings", [] as [&str; 0])
            .name("index_testings_on_last_name_and_first_name");
        s.add_index("testings", ["last_name", "first_name"]);
        s.remove_index("testings", "last_name_and_first_name");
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

/// What Rails records for `refute index_name_exists?`: SQLite answers `nil`, not `false`.
fn refuted(m: &Mig, exists: bool) -> serde_json::Value {
    if exists || m.dialect() != Dialect::Sqlite {
        serde_json::json!(exists)
    } else {
        serde_json::Value::Null
    }
}

/// `assert_match(/too long \(N characters\); the limit is M characters/, e.message)`: the name
/// is ASCII, so its characters are the bytes the databases limit.
fn check_too_long<T>(key: &str, r: &loco_orm::Result<T>, length: usize, limit: usize) {
    let message = r
        .as_ref()
        .err()
        .map(ToString::to_string)
        .unwrap_or_default();
    check_match(
        key,
        &message,
        &format!(r"too long \({length} characters\); the limit is {limit} characters"),
    );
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
    let mut m = setup().await;
    let good = "x".repeat(name_length(&m));
    let name = good.clone();
    m.apply(move |s| {
        s.add_index("testings", "foo").name(&name);
    })
    .await
    .unwrap_or_else(|e| panic!("add_index: {e}"));
    let exists = name_exists(&mut m, &good).await;
    check("L82", &exists);
    m.apply(move |s| {
        s.remove_index("testings", "foo").name(&good);
    })
    .await
    .unwrap_or_else(|e| panic!("remove_index: {e}"));
}

#[tokio::test]
async fn migration__index__test_add_index_does_not_accept_too_long_index_names() {
    let mut m = setup().await;
    let limit = name_length(&m);
    let too_long = "x".repeat(limit + 1);
    let named = too_long.clone();
    let r = m
        .apply(move |s| {
            s.add_index("testings", "foo").name(&named);
        })
        .await;
    check_err("L89", &r);
    check_too_long("L92", &r, too_long.len(), limit);
    let exists = name_exists(&mut m, &too_long).await;
    check("L94", &refuted(&m, exists));
    let good = "x".repeat(limit);
    m.apply(move |s| {
        s.add_index("testings", "foo").name(&good);
    })
    .await
    .unwrap_or_else(|e| panic!("add_index: {e}"));
}

#[tokio::test]
async fn migration__index__test_add_index_fallback_to_short_name() {
    let mut m = setup().await;
    let _ = m
        .apply(|s| {
            s.add_index(
                "testings",
                ["foo", "bar", "first_name", "last_name", "administrator"],
            );
        })
        .await;
    let exists = name_exists(
        &mut m,
        "idx_on_foo_bar_first_name_last_name_administrator_5939248142",
    )
    .await;
    check("L122", &exists);
}

#[tokio::test]
async fn migration__index__test_internal_index_with_name_matching_database_limit() {
    // `internal: true` only lifts Rails' reserved-name check; the name and its length are what is asserted.
    let mut m = setup().await;
    let good = "x".repeat(name_length(&m));
    let name = good.clone();
    m.apply(move |s| {
        s.add_index("testings", "foo").name(&name);
    })
    .await
    .unwrap_or_else(|e| panic!("add_index: {e}"));
    let exists = name_exists(&mut m, &good).await;
    check("L166", &exists);
    m.apply(move |s| {
        s.remove_index("testings", "foo").name(&good);
    })
    .await
    .unwrap_or_else(|e| panic!("remove_index: {e}"));
}

#[tokio::test]
async fn migration__index__test_index_symbol_names() {
    if known_gap(Dialect::Sqlite, "remove-index-by-name")
        || known_gap(Dialect::Postgres, "remove-index-by-name")
    {
        return;
    }
    let mut m = setup().await;
    m.apply(|s| {
        s.add_index("testings", "foo").name("symbol_index_name");
    })
    .await
    .unwrap_or_else(|e| panic!("add_index: {e}"));
    let exists = index_exists(
        m.db(),
        "testings",
        &["foo"],
        Some("symbol_index_name"),
        None,
    )
    .await;
    check("L172", &exists);
    m.apply(|s| {
        // `remove_index table_name, name: :symbol_index_name`
        s.remove_index("testings", [] as [&str; 0])
            .name("symbol_index_name");
    })
    .await
    .unwrap_or_else(|e| panic!("remove_index: {e}"));
    let exists = index_exists(
        m.db(),
        "testings",
        &["foo"],
        Some("symbol_index_name"),
        None,
    )
    .await;
    check("L175", &exists);
}

#[tokio::test]
async fn migration__index__test_remove_named_index() {
    if known_gap(Dialect::Sqlite, "remove-index-by-columns")
        || known_gap(Dialect::Postgres, "remove-index-by-columns")
    {
        return;
    }
    let mut m = setup().await;
    m.apply(|s| {
        s.add_index("testings", "foo")
            .name("index_testings_on_custom_index_name");
    })
    .await
    .unwrap_or_else(|e| panic!("add_index: {e}"));
    let exists = m.catalog().index_exists("testings", &["foo"]).await;
    check("L222", &exists);
    let r = m
        .apply(|s| {
            s.remove_index("testings", "custom_index_name");
        })
        .await;
    check_err("L224", &r);
    // `remove_index :testings, :foo` finds the index on `foo`, whatever its name.
    m.apply(|s| {
        s.remove_index("testings", "foo");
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

/// `connection.index_exists?("testings", "last_name", include: .., where: ..)`: an index on
/// `last_name` with exactly these included columns, and when given a predicate that
/// mentions `where_`.
async fn exists_with(m: &Mig, include: &[&str], where_: Option<&str>) -> bool {
    use loco_orm::reflect::Reflect;
    m.db()
        .schema()
        .indexes("testings")
        .await
        .unwrap_or_else(|e| panic!("indexes: {e}"))
        .iter()
        .any(|i| {
            i.columns == ["last_name"]
                && i.include == include
                && where_.is_none_or(|w| i.where_clause.as_deref().is_some_and(|c| c.contains(w)))
        })
}

#[tokio::test]
async fn migration__index__test_add_index_with_included_column() {
    // Rails guard: migration/index_test.rb:295 `skip unless supports_index_include?` (true on PostgreSQL only: postgresql_adapter.rb:204, abstract_adapter.rb:466); the manifest row says `dialects = ["postgres"]`.
    if rails_skipped() {
        return;
    }
    let mut m = setup().await;
    m.apply(|s| {
        s.add_index("testings", "last_name").include("foo");
    })
    .await
    .unwrap_or_else(|e| panic!("add_index: {e}"));
    let exists = exists_with(&m, &["foo"], None).await;
    check("L298", &exists);
    m.apply(|s| {
        s.remove_index("testings", "last_name");
    })
    .await
    .unwrap_or_else(|e| panic!("remove_index: {e}"));
    let exists = m.catalog().index_exists("testings", &["last_name"]).await;
    check("L301", &exists);
}

#[tokio::test]
async fn migration__index__test_add_index_with_multiple_included_columns() {
    // Rails guard: migration/index_test.rb:305 `skip unless supports_index_include?` (PostgreSQL only); the manifest row says `dialects = ["postgres"]`.
    if rails_skipped() {
        return;
    }
    let mut m = setup().await;
    m.apply(|s| {
        s.add_index("testings", "last_name").include(["foo", "bar"]);
    })
    .await
    .unwrap_or_else(|e| panic!("add_index: {e}"));
    let exists = exists_with(&m, &["foo", "bar"], None).await;
    check("L308", &exists);
    m.apply(|s| {
        s.remove_index("testings", "last_name");
    })
    .await
    .unwrap_or_else(|e| panic!("remove_index: {e}"));
    let exists = m.catalog().index_exists("testings", &["last_name"]).await;
    check("L311", &exists);
}

#[tokio::test]
async fn migration__index__test_add_index_with_included_column_and_where_clause() {
    // Rails guard: migration/index_test.rb:315 `skip unless supports_index_include?` (PostgreSQL only); the manifest row says `dialects = ["postgres"]`.
    if rails_skipped() {
        return;
    }
    let mut m = setup().await;
    m.apply(|s| {
        s.add_index("testings", "last_name")
            .include("foo")
            .where_("first_name = 'john doe'");
    })
    .await
    .unwrap_or_else(|e| panic!("add_index: {e}"));
    let exists = exists_with(&m, &["foo"], Some("john doe")).await;
    check("L318", &exists);
    m.apply(|s| {
        s.remove_index("testings", "last_name");
    })
    .await
    .unwrap_or_else(|e| panic!("remove_index: {e}"));
    let exists = exists_with(&m, &["foo"], Some("john doe")).await;
    check("L321", &exists);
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
async fn migration__index__test_rename_index() {
    let mut m = setup().await;
    m.apply(|s| {
        s.add_index("testings", "foo").name("old_idx");
    })
    .await
    .unwrap_or_else(|e| panic!("add_index: {e}"));
    m.apply(|s| s.rename_index("testings", "old_idx", "new_idx"))
        .await
        .unwrap_or_else(|e| panic!("rename_index: {e}"));
    let old_exists = name_exists(&mut m, "old_idx").await;
    check("L36", &refuted(&m, old_exists));
    let new_exists = name_exists(&mut m, "new_idx").await;
    check_passes("L37", new_exists);
}

#[tokio::test]
async fn migration__index__test_rename_index_with_symbol() {
    let mut m = setup().await;
    // The names are Ruby symbols; here a name is a string either way, so the two are
    // given as owned strings built from the symbols' text.
    let (old, new) = (String::from("old_idx"), String::from("new_idx"));
    let (a, b) = (old.clone(), new.clone());
    m.apply(move |s| {
        s.add_index("testings", "foo").name(&a);
    })
    .await
    .unwrap_or_else(|e| panic!("add_index: {e}"));
    let (a, b2) = (old.clone(), b.clone());
    m.apply(move |s| s.rename_index("testings", &a, &b2))
        .await
        .unwrap_or_else(|e| panic!("rename_index: {e}"));
    let old_exists = name_exists(&mut m, &old).await;
    check("L45", &refuted(&m, old_exists));
    let new_exists = name_exists(&mut m, &new).await;
    check_passes("L46", new_exists);
}

#[tokio::test]
async fn migration__index__test_rename_index_preserves_where_clause() {
    let mut m = setup().await;
    m.apply(|s| {
        s.add_index("testings", "foo")
            .name("old_idx")
            .where_("administrator");
    })
    .await
    .unwrap_or_else(|e| panic!("add_index: {e}"));
    m.apply(|s| s.rename_index("testings", "old_idx", "new_idx"))
        .await
        .unwrap_or_else(|e| panic!("rename_index: {e}"));
    let there = name_exists(&mut m, "new_idx").await;
    check_passes("L59", there);
    let new_where = catx::index_where(&mut m, "testings", "new_idx").await;
    // `assert_equal old_where, new_index.where`: the recorded value is Rails' old
    // predicate, which the renamed index must still have.
    check("L60", &new_where);
}

#[tokio::test]
async fn migration__index__test_rename_index_too_long() {
    let mut m = setup().await;
    let too_long = "x".repeat(name_length(&m) + 1);
    m.apply(|s| {
        s.add_index("testings", "foo").name("old_idx");
    })
    .await
    .unwrap_or_else(|e| panic!("add_index: {e}"));
    let limit = name_length(&m);
    let named = too_long.clone();
    let r = m
        .apply(move |s| s.rename_index("testings", "old_idx", &named))
        .await;
    check_err("L67", &r);
    check_too_long("L70", &r, too_long.len(), limit);
    let still = name_exists(&mut m, "old_idx").await;
    check_passes("L72", still);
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

/// `assert_nothing_raised { add_index(..) }`: SQLite records `[]`, PostgreSQL an opaque
/// `PG::Result`.
fn check_added(m: &Mig, key: &str, held: bool) {
    match m.dialect() {
        Dialect::Postgres => check_holds(key, held),
        Dialect::Sqlite => check(key, &mig::returned(held, mig::created(m.dialect()))),
    }
}

#[tokio::test]
async fn migration__index__test_add_index_which_already_exists_does_not_raise_error_with_option() {
    let mut m = setup().await;
    m.apply(|s| {
        s.add_index("testings", "foo");
    })
    .await
    .unwrap_or_else(|e| panic!("add_index: {e}"));
    let r = m
        .apply(|s| {
            s.add_index("testings", "foo").if_not_exists();
        })
        .await;
    check_added(&m, "L101", r.is_ok());
    check_passes("L105", index_named(&m, "index_testings_on_foo").await);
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
    check_passes("L111", index_named(&m, "index_testings_on_foo_bar").await);
    // The unique index has another (default) name, so it is not the one there.
    let r = m
        .apply(|s| {
            s.add_index("testings", ["foo", "bar"])
                .unique()
                .if_not_exists();
        })
        .await;
    check_added(&m, "L113", r.is_ok());
    check_passes(
        "L117",
        index_named(&m, "index_testings_on_foo_and_bar").await,
    );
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
    if known_gap(Dialect::Sqlite, "remove-index-by-name")
        || known_gap(Dialect::Postgres, "remove-index-by-name")
    {
        return;
    }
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
        // `remove_index(table_name, nil, name: "foo", if_exists: true)`
        s.remove_index("testings", [] as [&str; 0])
            .name("foo")
            .if_exists();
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

#[tokio::test]
async fn migration__index__test_add_index_attribute_length_limit() {
    let mut m = setup().await;
    // `length: { foo: 10, bar: nil }`: a prefix length on `foo` only (`bar` has none).
    m.apply(|s| {
        s.add_index("testings", ["foo", "bar"]).length("foo", 10);
    })
    .await
    .unwrap_or_else(|e| panic!("add_index: {e}"));
    check(
        "L233",
        &m.catalog().index_exists("testings", &["foo", "bar"]).await,
    );
}
