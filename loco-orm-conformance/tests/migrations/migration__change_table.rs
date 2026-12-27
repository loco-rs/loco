//! `migration/change_table_test.rb`.
//!
//! Rails yields a `Table` whose connection is a `Minitest::Mock` and checks in
//! `teardown` (`assert @connection.verify`, L13) that exactly the expected
//! connection calls were made. loco-orm's `change_table` records one operation
//! per call (§10.2), so the mock is the recorded operation list (D66 addendum):
//! `mig::Mock::expect` names the operation each Rails expectation corresponds to,
//! and `verify` compares it with what `change_table` recorded.
use loco_orm::migrate::{
    ColumnSpec, ColumnType, DefaultValue, Deferral, Direction, Migrations, Migrator, RecordedOp,
    Schema, TableBuilder,
};
use loco_orm::reflect::IndexMatch;
use loco_orm_conformance::mig::{self, Mock, Step};
use loco_orm_conformance::oracle::Dialect as OracleDialect;
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn migration__change_table__test_integer_creates_integer_column() {
    let _cx = Cx::new(&[]).await;
    let mut mock = Mock::new();
    mock.expect("add_column", "delete_me", "foo")
        .expect("add_column", "delete_me", "bar");
    // `t.integer :foo, :bar`: loco-orm takes one column per call.
    let (ops, args) = both(|t| {
        t.integer("foo").null();
        t.integer("bar").null();
    });
    let typed = args.iter().all(|op| adds(op, &ColumnType::Integer));
    check("L13", &(mock.verify(&ops) && typed));
}

#[tokio::test]
async fn migration__change_table__test_index_creates_index_with_options() {
    let _cx = Cx::new(&[]).await;
    let mut mock = Mock::new();
    // The description names the index; `unique: true` is read back from the recorded one.
    mock.expect("add_index", "delete_me", "index_delete_me_on_bar");
    let (ops, args) = both(|t| {
        t.index("bar").unique();
    });
    let unique =
        matches!(args.as_slice(), [RecordedOp::AddIndex(i)] if i.unique && i.columns == ["bar"]);
    check("L13", &(mock.verify(&ops) && unique));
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

/// What `change_table("delete_me", f)` records, with its arguments.
fn recorded(f: impl FnOnce(&mut TableBuilder)) -> Vec<RecordedOp> {
    let mut s = Schema::new();
    s.change_table("delete_me", f);
    s.recorded()
}

/// What `change_table("delete_me", f)` records: the descriptions, and the operations with
/// their arguments.
fn both(f: impl FnOnce(&mut TableBuilder)) -> (Vec<String>, Vec<RecordedOp>) {
    let mut s = Schema::new();
    s.change_table("delete_me", f);
    (s.operations(), s.recorded())
}

/// Whether `op` adds a column of type `ty` (`add_column table, name, :type`).
fn adds(op: &RecordedOp, ty: &ColumnType) -> bool {
    matches!(op, RecordedOp::AddColumn { column, .. } if column.ty == *ty)
}

/// The PostgreSQL statements of `change_table("delete_me", f)`.
fn planned(cx: &Cx, f: impl Fn(&mut TableBuilder) + Copy + Send + Sync + 'static) -> Vec<String> {
    let step = Step::new(move |s| {
        s.create_table("delete_me", |t| {
            t.integer("price");
            t.integer("discounted_price");
        });
        s.change_table("delete_me", f);
    });
    Migrator::new(cx.db(), Migrations::new().add(1, "planned", step))
        .plan(Direction::Up, Dialect::Postgres)
        .unwrap_or_else(|e| panic!("plan: {e}"))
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
    // `add_timestamps` is the two columns; `null: true` is read back from each.
    mock.expect("add_column", "delete_me", "created_at").expect(
        "add_column",
        "delete_me",
        "updated_at",
    );
    let (ops, args) = both(|t| {
        t.timestamps().null();
    });
    let nullable = args.iter().all(|op| {
        adds(op, &ColumnType::DateTime)
            && matches!(op, RecordedOp::AddColumn { column, .. } if column.null)
    });
    check("L13", &(mock.verify(&ops) && nullable));
}

#[tokio::test]
async fn migration__change_table__test_remove_timestamps_creates_updated_at_and_created_at() {
    let _cx = Cx::new(&[]).await;
    let mut mock = Mock::new();
    // `remove_timestamps` removes `updated_at`, then `created_at`, as Rails' `remove_columns` does.
    mock.expect("remove_columns", "delete_me", "updated_at")
        .expect("remove_columns", "delete_me", "created_at");
    let (ops, args) = both(|t| {
        t.remove_timestamps().null();
    });
    let nullable = args.iter().all(
        |op| matches!(op, RecordedOp::RemoveColumn { column: Some(column), .. } if column.null),
    );
    check("L13", &(mock.verify(&ops) && nullable));
}

#[tokio::test]
async fn migration__change_table__test_bigint_creates_bigint_column() {
    let _cx = Cx::new(&[]).await;
    let mut mock = Mock::new();
    mock.expect("add_column", "delete_me", "foo")
        .expect("add_column", "delete_me", "bar");
    // `t.bigint :foo, :bar`: loco-orm takes one column per call.
    let (ops, args) = both(|t| {
        t.bigint("foo").null();
        t.bigint("bar").null();
    });
    let typed = args.iter().all(|op| adds(op, &ColumnType::BigInteger));
    check("L13", &(mock.verify(&ops) && typed));
}

#[tokio::test]
async fn migration__change_table__test_string_creates_string_column() {
    let _cx = Cx::new(&[]).await;
    let mut mock = Mock::new();
    mock.expect("add_column", "delete_me", "foo")
        .expect("add_column", "delete_me", "bar");
    // `t.string :foo, :bar`: loco-orm takes one column per call.
    let (ops, args) = both(|t| {
        t.string("foo").null();
        t.string("bar").null();
    });
    let typed = args.iter().all(|op| adds(op, &ColumnType::Varchar(None)));
    check("L13", &(mock.verify(&ops) && typed));
}

#[tokio::test]
async fn migration__change_table__test_xml_creates_xml_column() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let mut mock = Mock::new();
    mock.expect("add_column", "delete_me", "foo")
        .expect("add_column", "delete_me", "bar");
    // `t.xml :foo, :bar`: loco-orm takes one column per call.
    let (ops, args) = both(|t| {
        t.xml("foo").null();
        t.xml("bar").null();
    });
    let typed = args.iter().all(|op| adds(op, &ColumnType::Xml));
    check("L13", &(mock.verify(&ops) && typed));
}

#[tokio::test]
async fn migration__change_table__test_json_creates_json_column() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let mut mock = Mock::new();
    mock.expect("add_column", "delete_me", "foo")
        .expect("add_column", "delete_me", "bar");
    // `t.json :foo, :bar`: loco-orm takes one column per call.
    let (ops, args) = both(|t| {
        t.json("foo").null();
        t.json("bar").null();
    });
    let typed = args.iter().all(|op| adds(op, &ColumnType::Json));
    check("L13", &(mock.verify(&ops) && typed));
}

#[tokio::test]
async fn migration__change_table__test_column_creates_column() {
    let _cx = Cx::new(&[]).await;
    let mut mock = Mock::new();
    mock.expect("add_column", "delete_me", "bar");
    // `t.column :bar, :integer`.
    let (ops, args) = both(|t| {
        t.integer("bar").null();
    });
    let typed = args.iter().all(|op| adds(op, &ColumnType::Integer));
    check("L13", &(mock.verify(&ops) && typed));
}

#[tokio::test]
async fn migration__change_table__test_column_creates_column_with_options() {
    let _cx = Cx::new(&[]).await;
    let mut mock = Mock::new();
    mock.expect("add_column", "delete_me", "bar");
    // `null: false`: the column is NOT NULL (loco-orm's default).
    let (ops, args) = both(|t| {
        t.integer("bar");
    });
    let not_null = matches!(
        args.as_slice(),
        [op @ RecordedOp::AddColumn { column, .. }]
            if !column.null && adds(op, &ColumnType::Integer)
    );
    check("L13", &(mock.verify(&ops) && not_null));
}

#[tokio::test]
async fn migration__change_table__test_column_creates_column_with_index() {
    let _cx = Cx::new(&[]).await;
    let mut mock = Mock::new();
    // `index: true`: Rails sends `add_column` then `add_index`; loco-orm records one
    // `add_column` that carries its index.
    mock.expect("add_column", "delete_me", "bar");
    let (ops, args) = both(|t| {
        t.integer("bar").null().index();
    });
    let with_index = matches!(
        args.as_slice(),
        [op @ RecordedOp::AddColumn { index: Some(i), .. }]
            if i.columns == ["bar"] && adds(op, &ColumnType::Integer)
    );
    check("L13", &(mock.verify(&ops) && with_index));
}

#[tokio::test]
async fn migration__change_table__test_change_changes_column() {
    let _cx = Cx::new(&[]).await;
    let mut mock = Mock::new();
    mock.expect("change_column", "delete_me", "bar");
    let (ops, args) = both(|t| {
        t.change("bar", |c| {
            c.string();
        });
    });
    let typed = matches!(
        args.as_slice(),
        [RecordedOp::ChangeColumn { column, .. }] if column.ty == ColumnType::Varchar(None)
    );
    check("L13", &(mock.verify(&ops) && typed));
}

#[tokio::test]
async fn migration__change_table__test_change_changes_column_with_options() {
    let _cx = Cx::new(&[]).await;
    let mut mock = Mock::new();
    mock.expect("change_column", "delete_me", "bar");
    let (ops, args) = both(|t| {
        t.change("bar", |c| {
            c.string().null();
        });
    });
    let nullable = matches!(
        args.as_slice(),
        [RecordedOp::ChangeColumn { column, .. }]
            if column.null && column.ty == ColumnType::Varchar(None)
    );
    check("L13", &(mock.verify(&ops) && nullable));
}

#[tokio::test]
async fn migration__change_table__test_change_default_changes_column() {
    let _cx = Cx::new(&[]).await;
    let mut mock = Mock::new();
    // `t.change_default :bar, :string` passes `:string` as the new default, with no `from:`.
    mock.expect("change_column_default", "delete_me", "bar");
    let (ops, args) = both(|t| t.change_default_to("bar", "string"));
    let to_string = matches!(
        args.as_slice(),
        [RecordedOp::ChangeDefault { from: None, to, .. }] if *to == DefaultValue::from("string")
    );
    check("L13", &(mock.verify(&ops) && to_string));
}

#[tokio::test]
async fn migration__change_table__test_change_null_changes_column() {
    let _cx = Cx::new(&[]).await;
    let mut mock = Mock::new();
    // `[:delete_me, :bar, true, nil]`: nullable, and no value for the NULL rows.
    mock.expect("change_column_null", "delete_me", "bar");
    let (ops, args) = both(|t| {
        t.change_null("bar", true);
    });
    let nullable = matches!(
        args.as_slice(),
        [RecordedOp::ChangeNull {
            null: true,
            backfill: None,
            ..
        }]
    );
    check("L13", &(mock.verify(&ops) && nullable));
}

#[tokio::test]
async fn migration__change_table__test_remove_drops_multiple_columns() {
    let _cx = Cx::new(&[]).await;
    // `remove_columns :delete_me, :bar, :baz` is one call for both columns.
    let args = recorded(|t| {
        t.remove_columns(["bar", "baz"]);
    });
    let one_call = matches!(
        args.as_slice(),
        [RecordedOp::RemoveColumns { names, .. }] if *names == ["bar", "baz"]
    );
    check("L13", &one_call);
}

#[tokio::test]
async fn migration__change_table__test_remove_drops_multiple_columns_when_column_options_are_given()
{
    let _cx = Cx::new(&[]).await;
    // `type: :string, null: false` is the definition the inverse adds back.
    let args = recorded(|t| {
        t.remove_columns_with(["bar", "baz"], |c| {
            c.string();
        });
    });
    let one_typed_call = matches!(
        args.as_slice(),
        [RecordedOp::RemoveColumns { names, columns: Some(columns), .. }]
            if *names == ["bar", "baz"]
                && columns
                    .iter()
                    .all(|c| !c.null && c.ty == ColumnType::Varchar(None))
    );
    check("L13", &one_typed_call);
}

#[tokio::test]
async fn migration__change_table__test_remove_index_removes_index_with_options() {
    let _cx = Cx::new(&[]).await;
    let mut mock = Mock::new();
    mock.expect("remove_index", "delete_me", "index_delete_me_on_bar");
    let (ops, args) = both(|t| {
        t.remove_index("bar").unique();
    });
    let unique =
        matches!(args.as_slice(), [RecordedOp::RemoveIndex(i)] if i.unique && i.columns == ["bar"]);
    check("L13", &(mock.verify(&ops) && unique));
}

#[tokio::test]
async fn migration__change_table__test_rename_renames_column() {
    let _cx = Cx::new(&[]).await;
    let mut mock = Mock::new();
    // The description names the old column; the new name is read back.
    mock.expect("rename_column", "delete_me", "bar");
    let (ops, args) = both(|t| t.rename("bar", "baz"));
    let renamed = matches!(args.as_slice(), [RecordedOp::RenameColumn { to, .. }] if to == "baz");
    check("L13", &(mock.verify(&ops) && renamed));
}

#[tokio::test]
async fn migration__change_table__test_rename_index_renames_index() {
    let _cx = Cx::new(&[]).await;
    let mut mock = Mock::new();
    // The description names the old index; the new name is read back.
    mock.expect("rename_index", "delete_me", "bar");
    let (ops, args) = both(|t| t.rename_index("bar", "baz"));
    let renamed = matches!(args.as_slice(), [RecordedOp::RenameIndex { to, .. }] if to == "baz");
    check("L13", &(mock.verify(&ops) && renamed));
}

#[tokio::test]
async fn migration__change_table__test_validate_check_constraint() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let mut mock = Mock::new();
    mock.expect("add_check_constraint", "delete_me", "price_check");
    mock.expect("validate_check_constraint", "delete_me", "price_check");
    let block = |t: &mut TableBuilder| {
        t.check_constraint_not_valid("price_check", "price > discounted_price");
        t.validate_check_constraint("price_check");
    };
    let (ops, args) = both(block);
    let with_sql = matches!(
        args.as_slice(),
        [RecordedOp::AddCheck { sql, .. }, _] if sql == "price > discounted_price"
    );
    // `validate: false`: the recorded operation does not say it, its SQL does.
    let not_valid = planned(&cx, block)
        .iter()
        .any(|sql| sql.contains("price > discounted_price") && sql.ends_with("NOT VALID"));
    check("L13", &(mock.verify(&ops) && with_sql && not_valid));
}

#[tokio::test]
async fn migration__change_table__test_validate_constraint() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let mut mock = Mock::new();
    mock.expect("add_check_constraint", "delete_me", "price_check");
    mock.expect("validate_constraint", "delete_me", "price_check");
    let block = |t: &mut TableBuilder| {
        t.check_constraint_not_valid("price_check", "price > discounted_price");
        t.validate_constraint("price_check");
    };
    let (ops, args) = both(block);
    let with_sql = matches!(
        args.as_slice(),
        [RecordedOp::AddCheck { sql, .. }, _] if sql == "price > discounted_price"
    );
    // `validate: false`: the recorded operation does not say it, its SQL does.
    let not_valid = planned(&cx, block)
        .iter()
        .any(|sql| sql.contains("price > discounted_price") && sql.ends_with("NOT VALID"));
    check("L13", &(mock.verify(&ops) && with_sql && not_valid));
}

#[tokio::test]
async fn migration__change_table__test_check_constraint_creates_check_constraint() {
    let _cx = Cx::new(&[]).await;
    let mut mock = Mock::new();
    mock.expect("add_check_constraint", "delete_me", "price_check");
    let (ops, args) = both(|t| {
        t.check_constraint("price_check", "price > discounted_price");
    });
    let with_sql = matches!(
        args.as_slice(),
        [RecordedOp::AddCheck { sql, .. }] if sql == "price > discounted_price"
    );
    check("L13", &(mock.verify(&ops) && with_sql));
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

/// What `ask` answers inside `change_table("delete_me", ..)`. The body is recorded more than once: the
/// last answer counts.
async fn asked(
    m: &mut loco_orm_conformance::mig::Mig,
    ask: fn(&mut TableBuilder) -> bool,
) -> Option<bool> {
    let answer = std::sync::Arc::new(std::sync::Mutex::new(None));
    let log = answer.clone();
    m.apply(move |s| {
        s.change_table("delete_me", |t| *log.lock().unwrap() = Some(ask(t)));
    })
    .await
    .unwrap_or_else(|e| panic!("change_table: {e}"));
    let answer = *answer.lock().unwrap();
    answer
}

/// `t.index_exists?(:bar)`. Rails' mock answers `nil` and the test asserts that it was asked (L13);
/// here the answer is the database's, which has the index.
#[tokio::test]
async fn migration__change_table__test_index_exists() {
    let mut m = delete_me(false).await;
    check("L13", &asked(&mut m, |t| t.index_exists("bar")).await);
    let other = asked(&mut m, |t| t.index_exists("id")).await;
    check_held("L13#0", &["assert"], other == Some(false));
}

/// `t.index_exists?(:bar, unique: true)`: an index on `bar` that is unique.
#[tokio::test]
async fn migration__change_table__test_index_exists_with_options() {
    let unique = |t: &mut TableBuilder| t.has_index(&IndexMatch::on("bar").unique(true));
    let mut m = delete_me(true).await;
    check("L13", &asked(&mut m, unique).await);
    m.apply(|s| {
        s.remove_index("delete_me", "bar");
        s.add_index("delete_me", "bar");
    })
    .await
    .unwrap_or_else(|e| panic!("add_index: {e}"));
    let plain = asked(&mut m, unique).await;
    check_held("L13#0", &["assert"], plain == Some(false));
}

/// `t.check_constraint_exists?(name: "price_check")` is false on a table with no such check.
#[tokio::test]
async fn migration__change_table__test_check_constraint_exists() {
    let ask = |t: &mut TableBuilder| t.check_constraint_exists("price_check");
    let mut m = delete_me(false).await;
    // `assert_not`: Rails' mock answers nil.
    let exists = asked(&mut m, ask).await;
    check("L362", &exists.filter(|yes| *yes));
    // Once the check exists the answer is yes: a "no" to everything would not pass.
    m.apply(|s| s.add_check_constraint("delete_me", "price_check", "bar > 0"))
        .await
        .unwrap_or_else(|e| panic!("add_check_constraint: {e}"));
    let now = asked(&mut m, ask).await;
    check_held("L362#0", &["refute"], now == Some(true));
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
    let (ops, args) = both(|t| {
        t.unique_constraint(["foo"])
            .deferrable()
            .name("unique_constraint");
    });
    let with_options = matches!(
        args.as_slice(),
        [RecordedOp::AddUniqueConstraint(u)]
            if u.columns == ["foo"] && u.deferrable == Some(Deferral::Deferred) && u.name_given
    );
    check("L13", &(mock.verify(&ops) && with_options));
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
    let (ops, args) = both(|t| {
        t.exclusion_constraint("daterange(start_date, end_date) WITH &&")
            .using("gist")
            .where_("start_date IS NOT NULL AND end_date IS NOT NULL")
            .name("date_overlap");
    });
    let with_options = matches!(
        args.as_slice(),
        [RecordedOp::AddExclusionConstraint(e)]
            if e.expression == "daterange(start_date, end_date) WITH &&"
                && e.using.as_deref() == Some("gist")
                && e.where_.as_deref()
                    == Some("start_date IS NOT NULL AND end_date IS NOT NULL")
                && e.name_given
    );
    check("L13", &(mock.verify(&ops) && with_options));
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
    // `t.primary_key :id, first: true` is `t.id()`; `first:` is MySQL's column position, which
    // loco-orm has no word for.
    let (ops, args) = both(|t| {
        t.id();
    });
    let key = matches!(
        args.as_slice(),
        [op @ RecordedOp::AddColumn { column, .. }]
            if column.primary_key && adds(op, &ColumnType::BigInteger)
    );
    check("L13", &(mock.verify(&ops) && key));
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
