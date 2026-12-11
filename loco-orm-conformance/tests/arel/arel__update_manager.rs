//! `arel/update_manager_test.rb`: `UpdateManager` statements, ported as
//! `Query::change()…update_all`. Setting the key is a compile-fail case
//! (`tests/ui/arel__update_manager__test_set_takes_a_list_of_lists.rs`).

use loco_orm_conformance::arel::User;
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn arel__update_manager__test_set_updates_with_null() {
    let cx = Cx::arel().await;
    let update = User::query().all_rows().change().name(None::<String>);
    let (n, sql) = capture(update.update_all(cx.db())).await;
    n.expect("update");
    // Rails inlines NULL; loco-orm binds `None`.
    check_sql("L82", &sql);
}

#[tokio::test]
async fn arel__update_manager__test_should_not_quote_sql_literals() {
    let cx = Cx::arel().await;
    // Rails' `BindParam` is a `?`; a typed value binds, so `SET "name" = ?`.
    let update = User::query()
        .all_rows()
        .change()
        .name(Some("x".to_string()));
    let (n, sql) = capture(update.update_all(cx.db())).await;
    n.expect("update");
    check_sql("L12", &sql);
}

#[tokio::test]
async fn arel__update_manager__test_set_takes_a_string() {
    let cx = Cx::arel().await;
    // `um.set Nodes::SqlLiteral.new "foo = bar"`: compiled, `foo` is no column of users (D3515).
    let q = loco_orm::raw::update("users").set_sql("foo = bar");
    check_sql(
        "L90",
        &loco_orm_conformance::sql::Sql::of(&q, cx.db().dialect()),
    );
}

#[tokio::test]
async fn arel__update_manager__test_table_chains() {
    let cx = Cx::arel().await;
    // `um.table(table)` returns the manager: `UPDATE "users"`
    let q = loco_orm::raw::update("users");
    check_node_sql(
        "L119",
        &loco_orm_conformance::sql::Sql::of(&q, cx.db().dialect()),
    );
}

#[tokio::test]
async fn arel__update_manager__test_where_chains() {
    let cx = Cx::arel().await;
    // `um.where(table["id"].eq(1))` returns the manager; the condition is the typed one, written in place
    let cond = User::filter(User::id.eq(Id::new(1)))
        .to_sql_inline(cx.db().dialect())
        .unwrap();
    let text = cond.split_once(" WHERE ").unwrap().1.to_owned();
    let q = loco_orm::raw::update("users").where_sql(&text);
    check_node_sql(
        "L151",
        &loco_orm_conformance::sql::Sql::of(&q, cx.db().dialect()),
    );
}
