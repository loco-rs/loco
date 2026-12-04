//! `arel/insert_manager_test.rb`: `InsertManager` statements, ported as
//! `User::new()…insert(db)` and `User::insert_many(rows).run(tx)` (D75: no `RETURNING`).
//! The values are bound; Rails inlines them.

use loco_orm_conformance::arel::User;
use loco_orm_conformance::prelude::*;

// The PostgreSQL database outlives a test: leave `users` empty for the next insert.
async fn clear(cx: &Cx) {
    User::filter(User::id.is_not_null())
        .delete_all(cx.db())
        .await
        .expect("clear users");
}

#[tokio::test]
async fn arel__insert_manager__test_insert_takes_a_list_of_lists() {
    let cx = Cx::arel().await;
    clear(&cx).await;
    let (n, sql) = capture(User::new().id(Id::new(1)).name("aaron").insert(cx.db())).await;
    n.expect("insert");
    check_sql("L116", &sql);
    clear(&cx).await;
}

#[tokio::test]
async fn arel__insert_manager__test_insert_defaults_the_table() {
    let cx = Cx::arel().await;
    clear(&cx).await;
    let (n, sql) = capture(User::new().id(Id::new(1)).name("aaron").insert(cx.db())).await;
    n.expect("insert");
    check_sql("L125", &sql);
    clear(&cx).await;
}

#[tokio::test]
async fn arel__insert_manager__test_values_accepts_sql_literals() {
    let cx = Cx::arel().await;
    clear(&cx).await;
    // `DEFAULT VALUES` is a row with no column set. `users.id` has no default in the
    // arel schema, so the database refuses the row; the statement is what Rails
    // recorded, so the result is not unwrapped.
    let (_n, sql) = capture(User::new().insert(cx.db())).await;
    check_sql("L194", &sql);
    clear(&cx).await;
}

#[tokio::test]
async fn arel__insert_manager__test_combo_combines_columns_and_values_list_in_order() {
    let cx = Cx::arel().await;
    clear(&cx).await;
    let rows =
        [(1, "aaron"), (2, "david")].map(|(id, name)| User::new().id(Id::new(id)).name(name));
    let (n, sql) = capture(
        cx.db()
            .transaction(async |tx| User::insert_many(rows).run(tx).await),
    )
    .await;
    n.expect("insert");
    check_sql("L209", &sql);
    clear(&cx).await;
}

#[tokio::test]
async fn arel__insert_manager__test_insert_inserts_time() {
    let cx = Cx::arel().await;
    clear(&cx).await;
    // Rails inserts `Time.now` and quotes it; the trace marks the value volatile, so the
    // oracle skips the SQL comparison and the port still runs the typed statement.
    // `users.id` has no default in the arel schema, so the database refuses the row
    // (as in `values_accepts_sql_literals`): the result is not unwrapped.
    let day = Date::from_ymd_opt(2026, 12, 2).expect("date");
    let (_n, sql) = capture(User::new().created_at(day).insert(cx.db())).await;
    check_sql("L106", &sql);
    clear(&cx).await;
}
