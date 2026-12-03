//! `migration/references_index_test.rb`.
//!
//! The table is `testings` (`references_index_test.rb:11`). Default index
//! names are Rails' (`index_testings_on_foo_id`, and `index_testings_on_foo` for a
//! polymorphic pair), so every row checks the name too. A custom name goes through
//! `index(false)` plus `t.index(..).name(..)` (a `references` index has no name
//! option). No row here wants a foreign key (Rails' default), so each
//! `references` says `foreign_key(false)`.
use loco_orm_conformance::mig::Mig;
use loco_orm_conformance::prelude::*;

const TABLE: &str = "testings";

/// `connection.index_exists?(table, columns[, name:][, unique: true])`.
async fn index_exists(m: &mut Mig, columns: &[&str], name: Option<&str>, unique: bool) -> bool {
    m.catalog()
        .indexes(TABLE)
        .await
        .iter()
        .any(|i| i.columns == columns && name.is_none_or(|n| i.name == n) && (!unique || i.unique))
}

async fn empty_table() -> Mig {
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table(TABLE, |t| {
            t.id();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create_table: {e}"));
    m
}

#[tokio::test]
async fn migration__references_index__test_creates_index() {
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table(TABLE, |t| {
            t.id();
            t.references("foo_id", "foos")
                .index(true)
                .foreign_key(false);
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create_table: {e}"));
    let exists = index_exists(&mut m, &["foo_id"], Some("index_testings_on_foo_id"), false).await;
    check("L25", &exists);
}

#[tokio::test]
async fn migration__references_index__test_creates_index_by_default_even_if_index_option_is_not_passed(
) {
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table(TABLE, |t| {
            t.id();
            t.references("foo_id", "foos").foreign_key(false);
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create_table: {e}"));
    let exists = index_exists(&mut m, &["foo_id"], Some("index_testings_on_foo_id"), false).await;
    check("L43", &exists);
}

#[tokio::test]
async fn migration__references_index__test_does_not_create_index_explicit() {
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table(TABLE, |t| {
            t.id();
            t.references("foo_id", "foos")
                .index(false)
                .foreign_key(false);
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create_table: {e}"));
    let exists = index_exists(&mut m, &["foo_id"], Some("index_testings_on_foo_id"), false).await;
    check("L51", &exists);
}

#[tokio::test]
async fn migration__references_index__test_creates_index_with_options() {
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table(TABLE, |t| {
            t.id();
            t.references("foo_id", "foos")
                .index(false)
                .foreign_key(false);
            t.index("foo_id").name("index_testings_on_yo_momma");
            t.references("bar_id", "bars")
                .index(false)
                .foreign_key(false);
            t.index("bar_id").name("index_testings_on_bar_id").unique();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create_table: {e}"));
    let named = index_exists(
        &mut m,
        &["foo_id"],
        Some("index_testings_on_yo_momma"),
        false,
    )
    .await;
    check("L60", &named);
    let unique = index_exists(&mut m, &["bar_id"], Some("index_testings_on_bar_id"), true).await;
    check("L61", &unique);
}

#[tokio::test]
async fn migration__references_index__test_creates_polymorphic_index() {
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table(TABLE, |t| {
            t.id();
            t.morph("foo");
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create_table: {e}"));
    let exists = index_exists(
        &mut m,
        &["foo_type", "foo_id"],
        Some("index_testings_on_foo"),
        false,
    )
    .await;
    check("L69", &exists);
}

#[tokio::test]
async fn migration__references_index__test_creates_polymorphic_index_with_custom_name() {
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table(TABLE, |t| {
            t.id();
            t.string("foo_type");
            t.big_integer("foo_id");
            t.index(["foo_type", "foo_id"]).name("testings_foo_index");
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create_table: {e}"));
    let exists = index_exists(
        &mut m,
        &["foo_type", "foo_id"],
        Some("testings_foo_index"),
        false,
    )
    .await;
    check("L77", &exists);
}

#[tokio::test]
async fn migration__references_index__test_creates_index_for_existing_table() {
    let mut m = empty_table().await;
    m.apply(|s| {
        s.change_table(TABLE, |t| {
            t.references("foo_id", "foos")
                .index(true)
                .foreign_key(false);
        });
    })
    .await
    .unwrap_or_else(|e| panic!("change_table: {e}"));
    let exists = index_exists(&mut m, &["foo_id"], Some("index_testings_on_foo_id"), false).await;
    check("L86", &exists);
}

#[tokio::test]
async fn migration__references_index__test_creates_index_for_existing_table_even_if_index_option_is_not_passed(
) {
    let mut m = empty_table().await;
    m.apply(|s| {
        s.change_table(TABLE, |t| {
            t.references("foo_id", "foos").foreign_key(false);
        });
    })
    .await
    .unwrap_or_else(|e| panic!("change_table: {e}"));
    let exists = index_exists(&mut m, &["foo_id"], Some("index_testings_on_foo_id"), false).await;
    check("L95", &exists);
}

#[tokio::test]
async fn migration__references_index__test_does_not_create_index_for_existing_table_explicit() {
    let mut m = empty_table().await;
    m.apply(|s| {
        s.change_table(TABLE, |t| {
            t.references("foo_id", "foos")
                .index(false)
                .foreign_key(false);
        });
    })
    .await
    .unwrap_or_else(|e| panic!("change_table: {e}"));
    let exists = index_exists(&mut m, &["foo_id"], Some("index_testings_on_foo_id"), false).await;
    check("L104", &exists);
}

#[tokio::test]
async fn migration__references_index__test_creates_polymorphic_index_for_existing_table() {
    let mut m = empty_table().await;
    m.apply(|s| {
        s.change_table(TABLE, |t| {
            t.morph("foo");
        });
    })
    .await
    .unwrap_or_else(|e| panic!("change_table: {e}"));
    let exists = index_exists(
        &mut m,
        &["foo_type", "foo_id"],
        Some("index_testings_on_foo"),
        false,
    )
    .await;
    check("L113", &exists);
}

#[tokio::test]
async fn migration__references_index__test_creates_polymorphic_index_for_existing_table_with_custom_name(
) {
    let mut m = empty_table().await;
    m.apply(|s| {
        s.change_table(TABLE, |t| {
            t.string("foo_type");
            t.big_integer("foo_id");
            t.index(["foo_type", "foo_id"]).name("testings_foo_index");
        });
    })
    .await
    .unwrap_or_else(|e| panic!("change_table: {e}"));
    let exists = index_exists(
        &mut m,
        &["foo_type", "foo_id"],
        Some("testings_foo_index"),
        false,
    )
    .await;
    check("L122", &exists);
}
