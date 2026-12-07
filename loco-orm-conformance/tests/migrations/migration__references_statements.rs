//! `migration/references_statements_test.rb`.
//!
//! Setup (`references_statements_test.rb:10`): `test_models` plus an integer
//! `supplier_id` with an index. Rails' `add_reference` adds no foreign key by
//! default, so every port here says `foreign_key(false)` (D76.3).
//!
//! Not ported (GAPS-PP): the `polymorphic: { default: .. }` and
//! `polymorphic: true, null: false` rows, because `TableBuilder::morph` has no
//! options for the type column.
use loco_orm_conformance::mig::{self, Mig};
use loco_orm_conformance::oracle::Dialect;
use loco_orm_conformance::prelude::*;

const TABLE: &str = "test_models";

/// `column_exists?(table, name, :integer)`: an integer family column.
async fn integer_column(m: &mut Mig, name: &str) -> bool {
    m.catalog()
        .column(TABLE, name)
        .await
        .is_some_and(|c| c.sql_type.to_lowercase().contains("int"))
}

/// `column_exists?(table, name, :string)`.
async fn string_column(m: &mut Mig, name: &str) -> bool {
    m.catalog().column(TABLE, name).await.is_some_and(|c| {
        let t = c.sql_type.to_lowercase();
        t.contains("char") || t.contains("text")
    })
}

async fn index_exists(m: &mut Mig, columns: &[&str]) -> bool {
    m.catalog().index_exists(TABLE, columns).await
}

/// The test's `setup`, plus the `users` table the Rails schema provides.
async fn setup() -> Mig {
    let mut m = Mig::new().await;
    m.test_models().await;
    m.apply(|s| {
        s.create_table("users", |t| {
            t.id();
        });
        s.add_column(TABLE, "supplier_id", |c| {
            c.integer().null();
        });
        s.add_index(TABLE, "supplier_id");
    })
    .await
    .unwrap_or_else(|e| panic!("setup: {e}"));
    m
}

/// `add_reference table_name, name` (no foreign key).
async fn add_reference(m: &mut Mig, name: &'static str, index: bool) {
    m.apply(move |s| {
        s.add_reference(TABLE, &format!("{name}_id"), "users")
            .null()
            .index(index)
            .foreign_key(false);
    })
    .await
    .unwrap_or_else(|e| panic!("add_reference: {e}"));
}

/// `add_reference table_name, name, polymorphic: true`: the type column, the id
/// column and an index on both (`morph`).
async fn add_polymorphic(m: &mut Mig, name: &'static str) {
    m.apply(move |s| {
        s.change_table(TABLE, |t| {
            t.morph(name);
        });
    })
    .await
    .unwrap_or_else(|e| panic!("morph: {e}"));
}

/// `with_polymorphic_column`.
async fn with_polymorphic_column(m: &mut Mig) {
    m.apply(|s| {
        s.add_column(TABLE, "supplier_type", |c| {
            c.string().null();
        });
        s.add_index(TABLE, ["supplier_id", "supplier_type"]);
    })
    .await
    .unwrap_or_else(|e| panic!("with_polymorphic_column: {e}"));
}

/// `remove_reference table_name, :supplier`.
async fn remove_supplier(m: &mut Mig) {
    m.apply(|s| {
        s.remove_reference(TABLE, "supplier_id", "suppliers")
            .null()
            .foreign_key(false);
    })
    .await
    .unwrap_or_else(|e| panic!("remove_reference: {e}"));
}

#[tokio::test]
async fn migration__references_statements__test_creates_reference_id_column() {
    let mut m = setup().await;
    add_reference(&mut m, "user", true).await;
    let exists = integer_column(&mut m, "user_id").await;
    check("L20", &exists);
}

#[tokio::test]
async fn migration__references_statements__test_primary_key_and_references_columns_should_be_identical_type(
) {
    let mut m = setup().await;
    add_reference(&mut m, "user", true).await;
    let pk = m.catalog().column("users", "id").await.map(|c| c.sql_type);
    let reference = m
        .catalog()
        .column(TABLE, "user_id")
        .await
        .map(|c| c.sql_type);
    // `assert_equal pk.sql_type, ref.sql_type`: the value is the reference's type
    // when it matches the key's, so a mismatch fails the comparison. SQLite spells
    // the key `integer` and the reference `bigint` (one 64-bit INTEGER affinity),
    // so the types are compared by affinity there.
    let affinity = |t: Option<String>| {
        t.map(|t| {
            if Dialect::current() == Dialect::Sqlite && t.to_lowercase().contains("int") {
                "INTEGER".to_owned()
            } else {
                t
            }
        })
    };
    let (pk, reference) = (affinity(pk), affinity(reference));
    let same = if pk == reference {
        reference
    } else {
        Some(format!("{pk:?} != {reference:?}"))
    };
    check("L27", &same);
}

#[tokio::test]
async fn migration__references_statements__test_does_not_create_reference_type_column() {
    let mut m = setup().await;
    add_reference(&mut m, "taggable", true).await;
    let exists = string_column(&mut m, "taggable_type").await;
    check("L32", &exists);
}

#[tokio::test]
async fn migration__references_statements__test_creates_reference_type_column() {
    let mut m = setup().await;
    add_polymorphic(&mut m, "taggable").await;
    let exists = string_column(&mut m, "taggable_type").await;
    check("L37", &exists);
}

#[tokio::test]
async fn migration__references_statements__test_does_not_create_reference_id_index_if_index_is_false(
) {
    let mut m = setup().await;
    add_reference(&mut m, "user", false).await;
    let exists = index_exists(&mut m, &["user_id"]).await;
    check("L42", &exists);
}

#[tokio::test]
async fn migration__references_statements__test_create_reference_id_index_even_if_index_option_is_not_passed(
) {
    let mut m = setup().await;
    add_reference(&mut m, "user", true).await;
    let exists = index_exists(&mut m, &["user_id"]).await;
    check("L47", &exists);
}

#[tokio::test]
async fn migration__references_statements__test_does_not_share_options_with_reference_type_column() {
    let mut m = setup().await;
    m.apply(|s| {
        s.change_table(TABLE, |t| {
            t.morph("taggable").null().key(|c| {
                c.integer().limit(2);
            });
        });
    })
    .await
    .unwrap_or_else(|e| panic!("morph: {e}"));
    // `column_exists?(table, :taggable_id, :integer, limit: 2)`: a two-byte integer.
    let id = m.catalog().column(TABLE, "taggable_id").await;
    let two_bytes = id.is_some_and(|c| c.sql_type.to_lowercase().contains("smallint"));
    check("L70", &two_bytes);
    let kind = m.catalog().column(TABLE, "taggable_type").await;
    let string = kind.as_ref().is_some_and(|c| {
        let t = c.sql_type.to_lowercase();
        t.contains("char") || t.contains("text")
    });
    check("L71", &string);
    // `assert_not column_exists?(.., :string, limit: 2)`: the type column has no limit.
    let limited = kind.is_some_and(|c| c.sql_type.contains("(2)"));
    check("L72", &limited);
}

#[tokio::test]
async fn migration__references_statements__test_creates_reference_id_with_specified_type() {
    let mut m = setup().await;
    m.apply(|s| {
        s.add_reference(TABLE, "user_id", "users")
            .null()
            .foreign_key(false)
            .key(|c| {
                c.string();
            });
    })
    .await
    .unwrap_or_else(|e| panic!("add_reference: {e}"));
    let exists = string_column(&mut m, "user_id").await;
    check("L87", &exists);
}

#[tokio::test]
async fn migration__references_statements__test_creates_polymorphic_index() {
    let mut m = setup().await;
    add_polymorphic(&mut m, "taggable").await;
    let exists = index_exists(&mut m, &["taggable_type", "taggable_id"]).await;
    check("L52", &exists);
}

#[tokio::test]
async fn migration__references_statements__test_creates_named_index() {
    let mut m = setup().await;
    m.apply(|s| {
        s.add_reference(TABLE, "tag_id", "tags")
            .null()
            .index(false)
            .foreign_key(false);
        s.add_index(TABLE, "tag_id")
            .name("index_taggings_on_tag_id");
    })
    .await
    .unwrap_or_else(|e| panic!("add_reference: {e}"));
    let named = m
        .catalog()
        .indexes(TABLE)
        .await
        .iter()
        .any(|i| i.name == "index_taggings_on_tag_id" && i.columns == ["tag_id"]);
    check("L77", &named);
}

#[tokio::test]
async fn migration__references_statements__test_creates_named_unique_index() {
    let mut m = setup().await;
    m.apply(|s| {
        s.add_reference(TABLE, "tag_id", "tags")
            .null()
            .index(false)
            .foreign_key(false);
        s.add_index(TABLE, "tag_id")
            .name("index_taggings_on_tag_id")
            .unique();
    })
    .await
    .unwrap_or_else(|e| panic!("add_reference: {e}"));
    let named = m
        .catalog()
        .indexes(TABLE)
        .await
        .iter()
        .any(|i| i.name == "index_taggings_on_tag_id" && i.columns == ["tag_id"] && i.unique);
    check("L82", &named);
}

#[tokio::test]
async fn migration__references_statements__test_deletes_reference_id_column() {
    let mut m = setup().await;
    remove_supplier(&mut m).await;
    let exists = integer_column(&mut m, "supplier_id").await;
    check("L92", &exists);
}

#[tokio::test]
async fn migration__references_statements__test_deletes_reference_id_index() {
    let mut m = setup().await;
    remove_supplier(&mut m).await;
    let exists = index_exists(&mut m, &["supplier_id"]).await;
    check("L97", &exists);
}

#[tokio::test]
async fn migration__references_statements__test_does_not_delete_reference_type_column() {
    let mut m = setup().await;
    with_polymorphic_column(&mut m).await;
    remove_supplier(&mut m).await;
    let id = integer_column(&mut m, "supplier_id").await;
    check("L104", &id);
    let kind = string_column(&mut m, "supplier_type").await;
    check("L105", &kind);
}

#[tokio::test]
async fn migration__references_statements__test_deletes_reference_type_column() {
    let mut m = setup().await;
    with_polymorphic_column(&mut m).await;
    remove_supplier(&mut m).await;
    m.apply(|s| {
        s.change_table(TABLE, |t| t.remove("supplier_type"));
    })
    .await
    .unwrap_or_else(|e| panic!("remove supplier_type: {e}"));
    let exists = string_column(&mut m, "supplier_type").await;
    check("L112", &exists);
}

#[tokio::test]
async fn migration__references_statements__test_deletes_polymorphic_index() {
    let mut m = setup().await;
    with_polymorphic_column(&mut m).await;
    remove_supplier(&mut m).await;
    m.apply(|s| {
        s.change_table(TABLE, |t| t.remove("supplier_type"));
    })
    .await
    .unwrap_or_else(|e| panic!("remove supplier_type: {e}"));
    let exists = index_exists(&mut m, &["supplier_id", "supplier_type"]).await;
    check("L119", &exists);
}

#[tokio::test]
async fn migration__references_statements__test_add_belongs_to_alias() {
    // `add_belongs_to` is `add_reference`.
    let mut m = setup().await;
    add_reference(&mut m, "user", true).await;
    let exists = integer_column(&mut m, "user_id").await;
    check("L125", &exists);
}

#[tokio::test]
async fn migration__references_statements__test_remove_belongs_to_alias() {
    // `remove_belongs_to` is `remove_reference`.
    let mut m = setup().await;
    remove_supplier(&mut m).await;
    let exists = integer_column(&mut m, "supplier_id").await;
    check("L130", &exists);
}

#[tokio::test]
async fn migration__references_statements__test_creates_reference_type_column_with_default() {
    let mut m = setup().await;
    // `add_reference table_name, :taggable, polymorphic: { default: "Photo" }`.
    m.apply(|s| {
        s.change_table(TABLE, |t| {
            t.morph("taggable").null().default("Photo");
        });
    })
    .await
    .unwrap_or_else(|e| panic!("morph: {e}"));
    let column = m.catalog().column(TABLE, "taggable_type").await;
    let exists = string_column(&mut m, "taggable_type").await
        && column.and_then(|c| c.default).as_deref() == Some("Photo");
    check("L57", &exists);
}

#[tokio::test]
async fn migration__references_statements__test_creates_reference_type_column_with_not_null() {
    // `create_table table_name, force: true`: the table replaces the setup's, so
    // the port starts without it.
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table(TABLE, |t| {
            t.id();
            t.morph("taggable");
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create_table: {e}"));
    let id = m.catalog().column(TABLE, "taggable_id").await;
    let kind = m.catalog().column(TABLE, "taggable_type").await;
    let id = integer_column(&mut m, "taggable_id").await && id.is_some_and(|c| !c.null);
    let kind = string_column(&mut m, "taggable_type").await && kind.is_some_and(|c| !c.null);
    check("L64", &id);
    check("L65", &kind);
}

// ---- `if_exists` / `if_not_exists` (D229) ------------------------------------------------

#[tokio::test]
async fn migration__references_statements__test_responds_to_if_exists_option() {
    let mut m = setup().await;
    with_polymorphic_column(&mut m).await;
    m.apply(|s| {
        s.remove_morph(TABLE, "nonexistent", |r| {
            r.if_exists();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("remove_reference if_exists: {e}"));
    // `assert_nothing_raised` records `nil` (PostgreSQL) or the rebuilt copy's name
    // (SQLite) when nothing was there to remove.
    let unchanged = !integer_column(&mut m, "nonexistent_id").await
        && string_column(&mut m, "supplier_type").await;
    check(
        "L135",
        &mig::returned(unchanged, mig::altered(m.dialect(), TABLE)),
    );
}

#[tokio::test]
async fn migration__references_statements__test_responds_to_if_not_exists_option() {
    let mut m = setup().await;
    with_polymorphic_column(&mut m).await;
    m.apply(|s| {
        s.add_morph(TABLE, "supplier", |r| {
            r.if_not_exists();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("add_reference if_not_exists: {e}"));
    // Both columns were there: `add_reference` returns `nil`.
    let kept = integer_column(&mut m, "supplier_id").await
        && string_column(&mut m, "supplier_type").await;
    check("L143", &mig::returned(kept, serde_json::Value::Null));
}
