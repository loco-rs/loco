//! `arel/attributes/attribute_test.rb`. Arel builds `Table.new(:users)` queries and
//! compares `to_sql`; a port runs the same query on the `FakeRecord` tables and
//! compares the captured statement.

use loco_orm_conformance::arel::User;
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn arel__attributes__attribute__test_not_eq_should_handle_nil() {
    let cx = Cx::arel().await;
    let q = User::filter(User::id.is_not_null()).select(User::id);
    let (rows, sql) = capture(q.all(cx.db())).await;
    rows.expect("query");
    check_sql("L27", &sql);
}

#[tokio::test]
async fn arel__attributes__attribute__test_eq_should_handle_nil() {
    let cx = Cx::arel().await;
    let q = User::filter(User::id.is_null()).select(User::id);
    let (rows, sql) = capture(q.all(cx.db())).await;
    rows.expect("query");
    check_sql("L412", &sql);
}

#[tokio::test]
async fn arel__attributes__attribute__test_maximum_should_generate_proper_sql() {
    let cx = Cx::arel().await;
    let (rows, sql) = capture(User::query().select(max(User::id)).all(cx.db())).await;
    rows.expect("query");
    check_sql("L337", &sql);
}

#[tokio::test]
async fn arel__attributes__attribute__test_minimum_should_generate_proper_sql() {
    let cx = Cx::arel().await;
    let (rows, sql) = capture(User::query().select(min(User::id)).all(cx.db())).await;
    rows.expect("query");
    check_sql("L353", &sql);
}

#[tokio::test]
async fn arel__attributes__attribute__test_asc_should_generate_asc_in_sql() {
    let cx = Cx::arel().await;
    let q = User::query().order_by(User::id.asc()).select(User::id);
    let (rows, sql) = capture(q.all(cx.db())).await;
    rows.expect("query");
    check_sql("L1063", &sql);
}

#[tokio::test]
async fn arel__attributes__attribute__test_gt_should_generate_in_sql() {
    let cx = Cx::arel().await;
    let q = User::filter(User::id.gt(Id::<User>::new(10))).select(User::id);
    let (rows, sql) = capture(q.all(cx.db())).await;
    rows.expect("query");
    // Rails inlines `10`; loco-orm binds it (sql-equivalences.toml: bind-vs-literal).
    check_sql("L75", &sql);
}
