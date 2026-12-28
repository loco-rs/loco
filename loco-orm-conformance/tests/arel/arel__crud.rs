//! `arel/crud_test.rb`: `compile_insert` / `compile_update` / `compile_delete`, compared by the whole compiled SQL of
//! the manager each returns (`observed: node_sql`).

use loco_orm_conformance::prelude::*;

/// A string as Rails writes it: `'1'`, with no type.
fn quoted(text: &str) -> loco_orm::raw::InsertValue {
    loco_orm::raw::InsertValue::literal(format!("'{}'", loco_orm::raw::quoting::quote_string(text)))
}

#[tokio::test]
async fn arel__crud__test_insert_should_call_insert_on_the_connection() {
    // Rails writes the string as an untyped literal, which PostgreSQL reads as the column's integer.
    let cx = Cx::arel().await;
    // `fc.compile_insert [[table[:id], "foo"]]`
    let q = loco_orm::raw::insert_values("users")
        .columns(["id"])
        .row([quoted("foo")]);
    check_subject_sql(3, &Sql::of(&q, cx.db().dialect()));
    check_node_sql("L41", &Sql::of(&q, cx.db().dialect()));
}

#[tokio::test]
async fn arel__crud__test_update_should_call_update_on_the_connection() {
    let cx = Cx::arel().await;
    // `fc.compile_update [[table[:id], "foo"]], id`
    // A raw update takes its assignments as text; the typed one takes no text for the key.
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
