//! `migration/change_table_test.rb`.
//!
//! Rails yields a `Table` whose connection is a `Minitest::Mock` and checks in
//! `teardown` (`assert @connection.verify`, L13) that exactly the expected
//! connection calls were made. loco-orm's `change_table` records one operation
//! per call (§10.2), so the mock is the recorded operation list (D66 addendum):
//! `mig::Mock::expect` names the operation each Rails expectation corresponds to,
//! and `verify` compares it with what `change_table` recorded.
use loco_orm_conformance::mig::{self, Mock};
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn migration__change_table__test_integer_creates_integer_column() {
    let _cx = Cx::new(&[]).await;
    let mut mock = Mock::new();
    mock.expect("add_column", "delete_me", "foo")
        .expect("add_column", "delete_me", "bar");
    // `t.integer :foo, :bar`: loco-orm takes one column per call.
    let ops = mig::change_table("delete_me", |t| {
        t.integer("foo").null();
        t.integer("bar").null();
    });
    check("L13", &mock.verify(&ops));
}

#[tokio::test]
async fn migration__change_table__test_index_creates_index_with_options() {
    let _cx = Cx::new(&[]).await;
    let mut mock = Mock::new();
    // `expect :add_index, nil, [:delete_me, :bar], unique: true`: loco-orm names a
    // unique index `uq_<table>_<cols>` and describes it by that name.
    mock.expect("add_index", "delete_me", "index_delete_me_on_bar");
    let ops = mig::change_table("delete_me", |t| {
        t.index("bar").unique();
    });
    check("L13", &mock.verify(&ops));
}

#[tokio::test]
async fn migration__change_table__test_remove_drops_single_column() {
    let _cx = Cx::new(&[]).await;
    let mut mock = Mock::new();
    mock.expect("remove_columns", "delete_me", "bar");
    let ops = mig::change_table("delete_me", |t| t.remove("bar"));
    check("L13", &mock.verify(&ops));
}

// ---- the rest of the file -------------------------------------------------------
//
// Each Rails expectation names one connection call; loco-orm records one operation
// per `change_table` call, described `<verb> <table>.<target>` (`Mock::expect`).
// Where Rails checks an option (`null: false`, `unique: true`), the port also reads
// the option back from the recorded operation (`Schema::recorded`, D76.1).

use loco_orm::migrate::{DefaultValue, RecordedOp, Schema, TableBuilder};

/// What `change_table("delete_me", f)` records, with its arguments.
fn recorded(f: impl FnOnce(&mut TableBuilder)) -> Vec<RecordedOp> {
    let mut s = Schema::new();
    s.change_table("delete_me", f);
    s.recorded()
}

#[tokio::test]
async fn migration__change_table__test_references_column_type_adds_id() {
    let _cx = Cx::new(&[]).await;
    let mut mock = Mock::new();
    // `t.references :customer` (loco-orm names the column and the table it points at).
    mock.expect("add_reference", "delete_me", "customer_id");
    let ops = mig::change_table("delete_me", |t| {
        t.references("customer_id", "customers");
    });
    check("L13", &mock.verify(&ops));
}

#[tokio::test]
async fn migration__change_table__test_remove_references_column_type_removes_id() {
    let _cx = Cx::new(&[]).await;
    let mut mock = Mock::new();
    mock.expect("remove_reference", "delete_me", "customer_id");
    let ops = mig::change_table("delete_me", |t| {
        t.remove_reference("customer_id", "customers");
    });
    check("L13", &mock.verify(&ops));
}

#[tokio::test]
async fn migration__change_table__test_add_belongs_to_works_like_add_references() {
    let _cx = Cx::new(&[]).await;
    let mut mock = Mock::new();
    // `belongs_to` is an alias of `references` in Rails; loco-orm has only `references`.
    mock.expect("add_reference", "delete_me", "customer_id");
    let ops = mig::change_table("delete_me", |t| {
        t.references("customer_id", "customers");
    });
    check("L13", &mock.verify(&ops));
}

#[tokio::test]
async fn migration__change_table__test_remove_belongs_to_works_like_remove_references() {
    let _cx = Cx::new(&[]).await;
    let mut mock = Mock::new();
    mock.expect("remove_reference", "delete_me", "customer_id");
    let ops = mig::change_table("delete_me", |t| {
        t.remove_reference("customer_id", "customers");
    });
    check("L13", &mock.verify(&ops));
}

#[tokio::test]
async fn migration__change_table__test_references_column_type_with_polymorphic_adds_type() {
    let _cx = Cx::new(&[]).await;
    let mut mock = Mock::new();
    // `polymorphic: true` is `morph`: the `_type` and `_id` columns and their index.
    mock.expect("add_column", "delete_me", "taggable_type")
        .expect("add_column", "delete_me", "taggable_id")
        .expect("add_index", "delete_me", "index_delete_me_on_taggable");
    let ops = mig::change_table("delete_me", |t| {
        t.morph("taggable");
    });
    check("L13", &mock.verify(&ops));
}

#[tokio::test]
async fn migration__change_table__test_references_column_type_with_polymorphic_and_options_null_is_false_adds_table_flag(
) {
    let _cx = Cx::new(&[]).await;
    let mut mock = Mock::new();
    mock.expect("add_column", "delete_me", "taggable_type")
        .expect("add_column", "delete_me", "taggable_id")
        .expect("add_index", "delete_me", "index_delete_me_on_taggable");
    // `null: false` is loco-orm's default: both columns are NOT NULL.
    let not_null = recorded(|t| {
        t.morph("taggable");
    })
    .iter()
    .all(|op| match op {
        RecordedOp::AddColumn { column, .. } => !column.null,
        _ => true,
    });
    let ops = mig::change_table("delete_me", |t| {
        t.morph("taggable");
    });
    check("L13", &(mock.verify(&ops) && not_null));
}

#[tokio::test]
async fn migration__change_table__test_timestamps_creates_updated_at_and_created_at() {
    let _cx = Cx::new(&[]).await;
    let mut mock = Mock::new();
    // `add_timestamps` is the two columns; `null: true` has no `timestamps()` option in
    // loco-orm, so the columns are NOT NULL here (left out of the check).
    mock.expect("add_column", "delete_me", "created_at").expect(
        "add_column",
        "delete_me",
        "updated_at",
    );
    let ops = mig::change_table("delete_me", |t| {
        t.timestamps();
    });
    check("L13", &mock.verify(&ops));
}

#[tokio::test]
async fn migration__change_table__test_remove_timestamps_creates_updated_at_and_created_at() {
    let _cx = Cx::new(&[]).await;
    let mut mock = Mock::new();
    mock.expect("remove_columns", "delete_me", "created_at")
        .expect("remove_columns", "delete_me", "updated_at");
    let ops = mig::change_table("delete_me", |t| {
        t.remove("created_at");
        t.remove("updated_at");
    });
    check("L13", &mock.verify(&ops));
}

#[tokio::test]
async fn migration__change_table__test_bigint_creates_bigint_column() {
    let _cx = Cx::new(&[]).await;
    let mut mock = Mock::new();
    mock.expect("add_column", "delete_me", "foo")
        .expect("add_column", "delete_me", "bar");
    let ops = mig::change_table("delete_me", |t| {
        t.bigint("foo").null();
        t.bigint("bar").null();
    });
    check("L13", &mock.verify(&ops));
}

#[tokio::test]
async fn migration__change_table__test_string_creates_string_column() {
    let _cx = Cx::new(&[]).await;
    let mut mock = Mock::new();
    mock.expect("add_column", "delete_me", "foo")
        .expect("add_column", "delete_me", "bar");
    let ops = mig::change_table("delete_me", |t| {
        t.string("foo").null();
        t.string("bar").null();
    });
    check("L13", &mock.verify(&ops));
}

#[tokio::test]
async fn migration__change_table__test_xml_creates_xml_column() {
    // PostgreSQL only in Rails (`current_adapter?(:PostgreSQLAdapter)`).
    // Rails guard: migration/change_table_test.rb:149 `if current_adapter?(:PostgreSQLAdapter)` around the json/xml/... tests; the manifest row says `dialects = ["postgres"]`.
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let mut mock = Mock::new();
    mock.expect("add_column", "delete_me", "foo")
        .expect("add_column", "delete_me", "bar");
    let ops = mig::change_table("delete_me", |t| {
        t.xml("foo").null();
        t.xml("bar").null();
    });
    check("L13", &mock.verify(&ops));
}

#[tokio::test]
async fn migration__change_table__test_json_creates_json_column() {
    // PostgreSQL only in Rails (`current_adapter?(:PostgreSQLAdapter)`).
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let mut mock = Mock::new();
    mock.expect("add_column", "delete_me", "foo")
        .expect("add_column", "delete_me", "bar");
    let ops = mig::change_table("delete_me", |t| {
        t.jsonb("foo").null();
        t.jsonb("bar").null();
    });
    check("L13", &mock.verify(&ops));
}

#[tokio::test]
async fn migration__change_table__test_column_creates_column() {
    let _cx = Cx::new(&[]).await;
    let mut mock = Mock::new();
    mock.expect("add_column", "delete_me", "bar");
    let ops = mig::change_table("delete_me", |t| {
        t.integer("bar").null();
    });
    check("L13", &mock.verify(&ops));
}

#[tokio::test]
async fn migration__change_table__test_column_creates_column_with_options() {
    let _cx = Cx::new(&[]).await;
    let mut mock = Mock::new();
    mock.expect("add_column", "delete_me", "bar");
    // `null: false`: the column is NOT NULL (loco-orm's default).
    let not_null = matches!(
        recorded(|t| {
            t.integer("bar");
        })
        .as_slice(),
        [RecordedOp::AddColumn { column, .. }] if !column.null
    );
    let ops = mig::change_table("delete_me", |t| {
        t.integer("bar");
    });
    check("L13", &(mock.verify(&ops) && not_null));
}

#[tokio::test]
async fn migration__change_table__test_column_creates_column_with_index() {
    let _cx = Cx::new(&[]).await;
    let mut mock = Mock::new();
    // `index: true`: Rails sends `add_column` then `add_index`; loco-orm records one
    // `add_column` that carries its index.
    mock.expect("add_column", "delete_me", "bar");
    let with_index = matches!(
        recorded(|t| {
            t.integer("bar").null().index();
        })
        .as_slice(),
        [RecordedOp::AddColumn { index: Some(i), .. }] if i.columns == ["bar"]
    );
    let ops = mig::change_table("delete_me", |t| {
        t.integer("bar").null().index();
    });
    check("L13", &(mock.verify(&ops) && with_index));
}

#[tokio::test]
async fn migration__change_table__test_change_changes_column() {
    let _cx = Cx::new(&[]).await;
    let mut mock = Mock::new();
    mock.expect("change_column", "delete_me", "bar");
    let ops = mig::change_table("delete_me", |t| {
        t.change("bar", |c| {
            c.string();
        });
    });
    check("L13", &mock.verify(&ops));
}

#[tokio::test]
async fn migration__change_table__test_change_changes_column_with_options() {
    let _cx = Cx::new(&[]).await;
    let mut mock = Mock::new();
    mock.expect("change_column", "delete_me", "bar");
    let nullable = matches!(
        recorded(|t| {
            t.change("bar", |c| {
                c.string().null();
            });
        })
        .as_slice(),
        [RecordedOp::ChangeColumn { column, .. }] if column.null
    );
    let ops = mig::change_table("delete_me", |t| {
        t.change("bar", |c| {
            c.string().null();
        });
    });
    check("L13", &(mock.verify(&ops) && nullable));
}

#[tokio::test]
async fn migration__change_table__test_change_default_changes_column() {
    let _cx = Cx::new(&[]).await;
    let mut mock = Mock::new();
    // `t.change_default :bar, :string` passes `:string` as the new default; loco-orm
    // also needs the old one (§3.8), here none.
    mock.expect("change_column_default", "delete_me", "bar");
    let ops = mig::change_table("delete_me", |t| {
        t.change_default("bar", DefaultValue::none(), "string");
    });
    check("L13", &mock.verify(&ops));
}

#[tokio::test]
async fn migration__change_table__test_change_null_changes_column() {
    let _cx = Cx::new(&[]).await;
    let mut mock = Mock::new();
    mock.expect("change_column_null", "delete_me", "bar");
    let ops = mig::change_table("delete_me", |t| {
        t.change_null("bar", true);
    });
    check("L13", &mock.verify(&ops));
}

#[tokio::test]
async fn migration__change_table__test_remove_drops_multiple_columns() {
    let _cx = Cx::new(&[]).await;
    let mut mock = Mock::new();
    // One `remove_columns :bar, :baz` is one `remove_column` per column here.
    mock.expect("remove_columns", "delete_me", "bar")
        .expect("remove_columns", "delete_me", "baz");
    let ops = mig::change_table("delete_me", |t| {
        t.remove("bar");
        t.remove("baz");
    });
    check("L13", &mock.verify(&ops));
}

#[tokio::test]
async fn migration__change_table__test_remove_drops_multiple_columns_when_column_options_are_given()
{
    let _cx = Cx::new(&[]).await;
    let mut mock = Mock::new();
    // `type: :string, null: false` only make the removal reversible in Rails; `remove`
    // takes no definition in loco-orm (`remove_column_with` does, outside a block).
    mock.expect("remove_columns", "delete_me", "bar")
        .expect("remove_columns", "delete_me", "baz");
    let ops = mig::change_table("delete_me", |t| {
        t.remove("bar");
        t.remove("baz");
    });
    check("L13", &mock.verify(&ops));
}

#[tokio::test]
async fn migration__change_table__test_remove_index_removes_index_with_options() {
    let _cx = Cx::new(&[]).await;
    let mut mock = Mock::new();
    mock.expect("remove_index", "delete_me", "index_delete_me_on_bar");
    let ops = mig::change_table("delete_me", |t| {
        t.remove_index("bar").unique();
    });
    check("L13", &mock.verify(&ops));
}

#[tokio::test]
async fn migration__change_table__test_rename_renames_column() {
    let _cx = Cx::new(&[]).await;
    let mut mock = Mock::new();
    mock.expect("rename_column", "delete_me", "bar");
    let ops = mig::change_table("delete_me", |t| t.rename("bar", "baz"));
    check("L13", &mock.verify(&ops));
}

#[tokio::test]
async fn migration__change_table__test_rename_index_renames_index() {
    let _cx = Cx::new(&[]).await;
    let mut mock = Mock::new();
    mock.expect("rename_index", "delete_me", "bar");
    let ops = mig::change_table("delete_me", |t| t.rename_index("bar", "baz"));
    check("L13", &mock.verify(&ops));
}

#[tokio::test]
async fn migration__change_table__test_validate_check_constraint() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let mut mock = Mock::new();
    mock.expect("add_check_constraint", "delete_me", "price_check");
    mock.expect("validate_check_constraint", "delete_me", "price_check");
    let ops = mig::change_table("delete_me", |t| {
        t.check_constraint_not_valid("price_check", "price > discounted_price");
        t.validate_check_constraint("price_check");
    });
    check("L13", &mock.verify(&ops));
}

#[tokio::test]
async fn migration__change_table__test_validate_constraint() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let mut mock = Mock::new();
    mock.expect("add_check_constraint", "delete_me", "price_check");
    // `validate_constraint` names the constraint as the database has it.
    mock.expect("validate_constraint", "delete_me", "price_check");
    let ops = mig::change_table("delete_me", |t| {
        t.check_constraint_not_valid("price_check", "price > discounted_price");
        t.validate_constraint("price_check");
    });
    check("L13", &mock.verify(&ops));
}

#[tokio::test]
async fn migration__change_table__test_check_constraint_creates_check_constraint() {
    let _cx = Cx::new(&[]).await;
    let mut mock = Mock::new();
    // loco-orm names a check as given (D2201).
    mock.expect("add_check_constraint", "delete_me", "price_check");
    let ops = mig::change_table("delete_me", |t| {
        t.check_constraint("price_check", "price > discounted_price");
    });
    check("L13", &mock.verify(&ops));
}

#[tokio::test]
async fn migration__change_table__test_remove_check_constraint_removes_check_constraint() {
    let _cx = Cx::new(&[]).await;
    let mut mock = Mock::new();
    mock.expect("remove_check_constraint", "delete_me", "price_check");
    // The check's SQL is given too, to be able to invert the removal.
    let ops = mig::change_table("delete_me", |t| {
        t.remove_check_constraint("price_check", "price > discounted_price");
    });
    check("L13", &mock.verify(&ops));
}

use loco_orm::migrate::{ColumnSpec, ColumnType};

/// What `remove_morph("taggable")` records, in order: the index, then `_id`, then
/// `_type` (Rails' single `remove_reference .. polymorphic: true`).
fn expect_remove_taggable(mock: &mut Mock) {
    mock.expect("remove_index", "delete_me", "index_delete_me_on_taggable")
        .expect("remove_column", "delete_me", "taggable_id")
        .expect("remove_column", "delete_me", "taggable_type");
}

#[tokio::test]
async fn migration__change_table__test_remove_references_column_type_with_polymorphic_removes_type()
{
    let _cx = Cx::new(&[]).await;
    let mut mock = Mock::new();
    expect_remove_taggable(&mut mock);
    let ops = mig::change_table("delete_me", |t| {
        t.remove_morph("taggable");
    });
    check("L13", &mock.verify(&ops));
}

#[tokio::test]
async fn migration__change_table__test_remove_references_column_type_with_polymorphic_and_options_null_is_false_removes_table_flag(
) {
    let _cx = Cx::new(&[]).await;
    let mut mock = Mock::new();
    expect_remove_taggable(&mut mock);
    // `null: false` is loco-orm's default: both removed columns are recorded NOT
    // NULL (what the inverse adds back).
    let mut s = Schema::new();
    s.change_table("delete_me", |t| {
        t.remove_morph("taggable");
    });
    let not_null = s.recorded().iter().all(|op| match op {
        RecordedOp::RemoveColumn { column, .. } => column.as_ref().is_some_and(|c| !c.null),
        _ => true,
    });
    check("L13", &(mock.verify(&s.operations()) && not_null));
}

/// Whether the `taggable_id` column `ops` add or remove is a string.
fn string_key(ops: &[RecordedOp]) -> bool {
    ops.iter().any(|op| match op {
        RecordedOp::AddColumn { column, .. } => is_string_key(Some(column)),
        RecordedOp::RemoveColumn { column, .. } => is_string_key(column.as_ref()),
        _ => false,
    })
}

fn is_string_key(column: Option<&ColumnSpec>) -> bool {
    column.is_some_and(|c| c.name == "taggable_id" && matches!(c.ty, ColumnType::Varchar(_)))
}

#[tokio::test]
async fn migration__change_table__test_references_column_type_with_polymorphic_and_type() {
    let _cx = Cx::new(&[]).await;
    let mut mock = Mock::new();
    mock.expect("add_column", "delete_me", "taggable_type")
        .expect("add_column", "delete_me", "taggable_id")
        .expect("add_index", "delete_me", "index_delete_me_on_taggable");
    // `type: :string` is `.key(|c| c.string())`.
    let mut s = Schema::new();
    s.change_table("delete_me", |t| {
        t.morph("taggable").key(|c| {
            c.string();
        });
    });
    check(
        "L13",
        &(mock.verify(&s.operations()) && string_key(&s.recorded())),
    );
}

#[tokio::test]
async fn migration__change_table__test_remove_references_column_type_with_polymorphic_and_type() {
    let _cx = Cx::new(&[]).await;
    let mut mock = Mock::new();
    expect_remove_taggable(&mut mock);
    let mut s = Schema::new();
    s.change_table("delete_me", |t| {
        t.remove_morph("taggable").key(|c| {
            c.string();
        });
    });
    check(
        "L13",
        &(mock.verify(&s.operations()) && string_key(&s.recorded())),
    );
}

#[tokio::test]
async fn migration__change_table__test_index_creates_index() {
    let _cx = Cx::new(&[]).await;
    let mut mock = Mock::new();
    mock.expect("add_index", "delete_me", "index_delete_me_on_bar");
    let ops = mig::change_table("delete_me", |t| {
        t.index("bar");
    });
    check("L13", &mock.verify(&ops));
}

// ---- `index_exists?` / `check_constraint_exists?` inside `change_table` (D120) -----------
//
// Rails' `Table#index_exists?` forwards to the connection, which the mock records. loco-orm's
// `TableBuilder` records DDL operations only; the question is asked of `db.schema()`
// (`index_exists`, `check_constraint_name_exists`, ported in migration__index / migration__check_constraint).

/// The table the `change_table` mock stands for: `delete_me` with a `bar` column.
async fn delete_me(unique: bool) -> loco_orm_conformance::mig::Mig {
    let mut m = loco_orm_conformance::mig::Mig::new().await;
    m.apply(move |s| {
        s.create_table("delete_me", |t| {
            t.id();
            t.integer("bar").null();
            if unique {
                t.index("bar").unique();
            } else {
                t.index("bar");
            }
        });
    })
    .await
    .unwrap_or_else(|e| panic!("setup: {e}"));
    m
}

/// `t.index_exists?(:bar)` inside `change_table`: the question is asked of the catalog, which
/// holds the index the table was built with (the mock's recorded call has the same answer, L13).
#[tokio::test]
async fn migration__change_table__test_index_exists() {
    let mut m = delete_me(false).await;
    check(
        "L13",
        &m.catalog().index_exists("delete_me", &["bar"]).await,
    );
}

/// `t.index_exists?(:bar, unique: true)`: an index on `bar` that is unique.
#[tokio::test]
async fn migration__change_table__test_index_exists_with_options() {
    let mut m = delete_me(true).await;
    let indexes = m.catalog().indexes("delete_me").await;
    check(
        "L13",
        &indexes.iter().any(|i| i.columns == ["bar"] && i.unique),
    );
}

/// `t.check_constraint_exists?(name: "price_check")` is false on a table with no such check.
#[tokio::test]
async fn migration__change_table__test_check_constraint_exists() {
    let mut m = delete_me(false).await;
    let exists = m
        .db()
        .schema()
        .check_constraint_name_exists("delete_me", "price_check")
        .await
        .unwrap_or_else(|e| panic!("check_constraint_name_exists: {e}"));
    // `assert_not`: Rails' mock answers nil; the catalog answers "no such check".
    check("L362", &exists.then_some(true));
    // The question is real: once the check exists, the catalog answers yes.
    m.apply(|s| s.add_check_constraint("delete_me", "price_check", "bar > 0"))
        .await
        .unwrap_or_else(|e| panic!("add_check_constraint: {e}"));
    let now = m
        .db()
        .schema()
        .check_constraint_name_exists("delete_me", "price_check")
        .await
        .unwrap_or_else(|e| panic!("check_constraint_name_exists: {e}"));
    // Rails' mock has no such answer, so there is no recorded one.
    assert!(now, "the added check is in the catalog");
}

// ---- `unique_constraint` / `exclusion_constraint` in `change_table` (D229) -------------

#[tokio::test]
async fn migration__change_table__test_unique_constraint_creates_unique_constraint() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let mut mock = Mock::new();
    mock.expect("add_unique_constraint", "delete_me", "unique_constraint");
    let ops = mig::change_table("delete_me", |t| {
        t.unique_constraint(["foo"])
            .deferrable()
            .name("unique_constraint");
    });
    check("L13", &mock.verify(&ops));
}

#[tokio::test]
async fn migration__change_table__test_remove_unique_constraint_removes_unique_constraint() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let mut mock = Mock::new();
    mock.expect("remove_unique_constraint", "delete_me", "unique_constraint");
    let ops = mig::change_table("delete_me", |t| {
        t.remove_unique_constraint_named("unique_constraint");
    });
    check("L13", &mock.verify(&ops));
}

#[tokio::test]
async fn migration__change_table__test_exclusion_constraint_creates_exclusion_constraint() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let mut mock = Mock::new();
    mock.expect("add_exclusion_constraint", "delete_me", "date_overlap");
    let ops = mig::change_table("delete_me", |t| {
        t.exclusion_constraint("daterange(start_date, end_date) WITH &&")
            .using("gist")
            .where_("start_date IS NOT NULL AND end_date IS NOT NULL")
            .name("date_overlap");
    });
    check("L13", &mock.verify(&ops));
}

#[tokio::test]
async fn migration__change_table__test_remove_exclusion_constraint_removes_exclusion_constraint() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let mut mock = Mock::new();
    mock.expect("remove_exclusion_constraint", "delete_me", "date_overlap");
    let ops = mig::change_table("delete_me", |t| {
        t.remove_exclusion_constraint_named("date_overlap");
    });
    check("L13", &mock.verify(&ops));
}

#[tokio::test]
async fn migration__change_table__test_primary_key_creates_primary_key_column() {
    let _cx = Cx::new(&[]).await;
    let mut mock = Mock::new();
    mock.expect("add_column", "delete_me", "id");
    // `t.primary_key :id, first: true`: the key column is added to the table; `first:` is MySQL's
    // column position, which loco-orm has no word for.
    let ops = mig::change_table("delete_me", |t| {
        t.bigint("id").primary_key();
    });
    check("L13", &mock.verify(&ops));
}

/// `with_change_table { |t| assert_equal :delete_me, t.name }` (D3611): the block's table name is
/// `TableBuilder::table_name`; the block issues nothing, so the mock has nothing to verify.
#[tokio::test]
async fn migration__change_table__test_table_name_set() {
    let _cx = Cx::new(&[]).await;
    let mock = Mock::new();
    let mut name = String::new();
    let ops = mig::change_table("delete_me", |t| {
        name = t.table_name().to_owned();
    });
    check("L348", &serde_json::json!({ "__sym": name }));
    check("L13", &mock.verify(&ops));
}
