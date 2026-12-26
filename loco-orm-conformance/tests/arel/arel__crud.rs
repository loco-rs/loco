//! `arel/crud_test.rb`: `compile_insert` / `compile_update` / `compile_delete`, compared by the whole compiled SQL of
//! the manager each returns (`observed: node_sql`).

use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn arel__crud__test_insert_should_call_insert_on_the_connection() {
    // Rails writes the string as an untyped literal, which PostgreSQL reads as the column's integer;
    // a value bound as text is refused there.
    if known_gap(
        loco_orm_conformance::oracle::Dialect::Postgres,
        "raw-insert-text-into-integer",
    ) {
        return;
    }
    let cx = Cx::arel().await;
    // `fc.compile_insert [[table[:id], "foo"]]`
    let q = loco_orm::raw::insert_values("users")
        .columns(["id"])
        .row([loco_orm::raw::InsertValue::bound("foo")]);
    check_subject_sql(3, &Sql::of(&q, cx.db().dialect()));
    check_node_sql("L41", &Sql::of(&q, cx.db().dialect()));
}

#[tokio::test]
async fn arel__crud__test_update_should_call_update_on_the_connection() {
    let cx = Cx::arel().await;
    // `fc.compile_update [[table[:id], "foo"]], id`
    let q = loco_orm::raw::update("users").set_sql("\"id\" = 'foo'");
    check_subject_sql(4, &Sql::of(&q, cx.db().dialect()));
    check_node_sql("L51", &Sql::of(&q, cx.db().dialect()));
}

#[tokio::test]
async fn arel__crud__test_delete_should_call_delete_on_the_connection() {
    let cx = Cx::arel().await;
    // `fc.compile_delete`
    let q = loco_orm::raw::delete_from("users");
    check_subject_sql(2, &Sql::of(&q, cx.db().dialect()));
    check_node_sql("L61", &Sql::of(&q, cx.db().dialect()));
}
