//! `arel/table_test.rb`. Most rows project nothing (`SELECT FROM`): na(R12), D66.

use loco_orm_conformance::arel::{User, Users2};
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn arel__table__test_take_should_add_a_limit() {
    let cx = Cx::arel().await;
    // `SELECT *` (D74 `star-vs-columns`); the limit is bound.
    let (rows, sql) = capture(User::query().limit(1).all(cx.db())).await;
    rows.expect("query");
    check_sql("L148", &sql);
}

#[tokio::test]
async fn arel__table__test_skip_should_add_an_offset() {
    let cx = Cx::arel().await;
    // Rails projects nothing and `OFFSET 2` stands alone; loco selects a column.
    let q = User::query().offset(2).select(User::id);
    let (rows, sql) = capture(q.all(cx.db())).await;
    rows.expect("query");
    check_sql("L42", &sql);
}

#[tokio::test]
async fn arel__table__test_having_adds_a_having_clause() {
    let cx = Cx::arel().await;
    let q = User::query()
        .having(User::id.eq(Id::<User>::new(10)))
        .select(User::id);
    // Rails only compiles this; SQLite refuses a bare HAVING at run time, so only the SQL is judged.
    let (_rows, sql) = capture(q.all(cx.db())).await;
    check_sql("L49", &sql);
}

#[tokio::test]
async fn arel__table__test_backwards_compat_join_takes_a_second_argument_for_join_type() {
    let cx = Cx::arel().await;
    let q = User::query()
        .left_join_as::<Users2, _, _>(User::id.eq(Users2::col(User::id)))
        .select(User::id);
    let (rows, sql) = capture(q.all(cx.db())).await;
    rows.expect("query");
    check_sql("L74", &sql);
}

#[tokio::test]
async fn arel__table__test_backwards_compat_join_creates_an_outer_join() {
    let cx = Cx::arel().await;
    let q = User::query()
        .left_join_as::<Users2, _, _>(User::id.eq(Users2::col(User::id)))
        .select(User::id);
    let (rows, sql) = capture(q.all(cx.db())).await;
    rows.expect("query");
    check_sql("L88", &sql);
}

#[tokio::test]
async fn arel__table__test_group_should_create_a_group() {
    let cx = Cx::arel().await;
    let q = User::query().group_by(User::id).select(User::id);
    let (rows, sql) = capture(q.all(cx.db())).await;
    rows.expect("query");
    check_sql("L100", &sql);
}

#[tokio::test]
async fn arel__table__test_where_returns_a_tree_manager() {
    let cx = Cx::arel().await;
    let q = User::query()
        .filter(User::id.eq(Id::<User>::new(1)))
        .select(User::id);
    let (rows, sql) = capture(q.all(cx.db())).await;
    rows.expect("query");
    check_sql("L169", &sql);
}
