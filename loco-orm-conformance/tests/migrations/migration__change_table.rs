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
    mock.expect("add_index", "delete_me", "uq_delete_me_bar");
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
