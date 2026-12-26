//! `arel/insert_manager_test.rb`: `InsertManager` statements, ported as
//! `User::new()…insert(db)` and `User::insert_all(rows).run(tx)` (D75: no `RETURNING`).
//! The values are bound; Rails inlines them.

use loco_orm_conformance::arel::{User, UserStamp};
use loco_orm_conformance::prelude::*;

// The PostgreSQL database outlives a test: leave `users` empty for the next insert.
async fn clear(cx: &Cx) {
    User::filter(User::id.is_not_null())
        .delete_all()
        .on(cx.db())
        .await
        .expect("clear users");
}

#[tokio::test]
async fn arel__insert_manager__test_insert_takes_a_list_of_lists() {
    let cx = Cx::arel().await;
    clear(&cx).await;
    let (n, sql) = capture(
        User::new()
            .set(User::id, Id::new(1))
            .set(User::name, "aaron")
            .insert()
            .on(cx.db()),
    )
    .await;
    n.expect("insert");
    check_sql("L116", &sql);
    clear(&cx).await;
}

#[tokio::test]
async fn arel__insert_manager__test_insert_defaults_the_table() {
    let cx = Cx::arel().await;
    clear(&cx).await;
    let (n, sql) = capture(
        User::new()
            .set(User::id, Id::new(1))
            .set(User::name, "aaron")
            .insert()
            .on(cx.db()),
    )
    .await;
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
    let (_n, sql) = capture(User::new().insert().on(cx.db())).await;
    check_sql("L194", &sql);
    clear(&cx).await;
}

#[tokio::test]
async fn arel__insert_manager__test_combo_combines_columns_and_values_list_in_order() {
    let cx = Cx::arel().await;
    clear(&cx).await;
    let rows = [(1, "aaron"), (2, "david")]
        .map(|(id, name)| User::new().set(User::id, Id::new(id)).set(User::name, name));
    let (n, sql) =
        Box::pin(capture(cx.db().transaction(async |tx| {
            User::insert_all(rows).run().on(tx).await
        })))
        .await;
    n.expect("insert");
    check_sql("L209", &sql);
    clear(&cx).await;
}

#[tokio::test]
async fn arel__insert_manager__test_insert_inserts_time() {
    // Rails' recorded text stores `2026-12-02 17:01:52 +0000` on SQLite; a bound time has no zone suffix.
    if known_gap(
        loco_orm_conformance::oracle::Dialect::Sqlite,
        "arel-time-with-zone",
    ) {
        return;
    }
    let cx = Cx::arel().await;
    clear(&cx).await;
    // Rails inserts `Time.now` and quotes it; the trace marks the value volatile but pins
    // one instant (2026-12-02 17:01:52 UTC). The port inserts that instant and
    // `check_sql_pinned` compares the statement and the bound value.
    // `users.id` has no default in the arel schema, so the database refuses the row
    // (as in `values_accepts_sql_literals`): the result is not unwrapped.
    let at = NaiveDateTime::new(
        Date::from_ymd_opt(2026, 12, 2).expect("date"),
        Time::from_hms_opt(17, 1, 52).expect("time"),
    );
    let (_n, sql) = capture(
        UserStamp::new()
            .set(UserStamp::created_at, at)
            .insert()
            .on(cx.db()),
    )
    .await;
    check_sql_pinned("L106", &sql);
    clear(&cx).await;
}

#[tokio::test]
async fn arel__insert_manager__test_insert_noop_for_empty_list() {
    let cx = Cx::arel().await;
    clear(&cx).await;
    // `insert [[id, 1]]`, then `insert []`: the empty list sends nothing.
    let (n, sql) = capture(async {
        let row = User::new().set(User::id, Id::new(1));
        row.insert().on(cx.db()).await?;
        User::insert_all([(); 0].map(|()| User::new()))
            .run()
            .on(cx.db())
            .await
    })
    .await;
    n.expect("insert");
    check_held("L135#0", &["assert_equal"], sql.statements.len() == 1);
    check_sql("L135", &sql);
    clear(&cx).await;
}

// ---- SQL literals as inserted values (unit XP, D3515): `raw::insert_values` writes
// `loco_orm::raw::InsertValue::literal(..)` as it is. The statements are compiled, not run (`*` is no value). ----

fn compiled(
    cx: &Cx,
    q: &impl loco_orm_conformance::sql::Renders,
) -> loco_orm_conformance::sql::Sql {
    loco_orm_conformance::sql::Sql::of(q, cx.db().dialect())
}

#[tokio::test]
async fn arel__insert_manager__test_insert_allows_sql_literals() {
    let cx = Cx::arel().await;
    // `manager.create_values([Arel.sql("*")])`
    let q = loco_orm::raw::insert_values("users").row([loco_orm::raw::InsertValue::literal("*")]);
    check_sql("L20", &compiled(&cx, &q));
}

#[tokio::test]
async fn arel__insert_manager__test_insert_works_with_multiple_values() {
    // Rails writes the string as an untyped literal, which PostgreSQL reads as the column's integer;
    // a value bound as text is refused there.
    if known_gap(
        loco_orm_conformance::oracle::Dialect::Postgres,
        "raw-insert-text-into-integer",
    ) {
        return;
    }
    let cx = Cx::arel().await;
    // `create_values_list([%w{1 david}, %w{2 kir}, ["3", Arel.sql("DEFAULT")]])`
    let q = loco_orm::raw::insert_values("users")
        .columns(["id", "name"])
        .row([
            loco_orm::raw::InsertValue::bound("1"),
            loco_orm::raw::InsertValue::bound("david"),
        ])
        .row([
            loco_orm::raw::InsertValue::bound("2"),
            loco_orm::raw::InsertValue::bound("kir"),
        ])
        .row([
            loco_orm::raw::InsertValue::bound("3"),
            loco_orm::raw::InsertValue::literal("DEFAULT"),
        ]);
    check_sql("L39", &compiled(&cx, &q));
}

#[tokio::test]
async fn arel__insert_manager__test_insert_literals_in_multiple_values_are_not_escaped() {
    let cx = Cx::arel().await;
    // `create_values_list([[Arel.sql("*")], [Arel.sql("DEFAULT")]])`
    let q = loco_orm::raw::insert_values("users")
        .columns(["name"])
        .row([loco_orm::raw::InsertValue::literal("*")])
        .row([loco_orm::raw::InsertValue::literal("DEFAULT")]);
    check_sql("L56", &compiled(&cx, &q));
}

#[tokio::test]
async fn arel__insert_manager__test_insert_works_with_multiple_single_values() {
    let cx = Cx::arel().await;
    // `create_values_list([%w{david}, %w{kir}, [Arel.sql("DEFAULT")]])`
    let q = loco_orm::raw::insert_values("users")
        .columns(["name"])
        .row([loco_orm::raw::InsertValue::bound("david")])
        .row([loco_orm::raw::InsertValue::bound("kir")])
        .row([loco_orm::raw::InsertValue::literal("DEFAULT")]);
    check_sql("L74", &compiled(&cx, &q));
}

#[tokio::test]
async fn arel__insert_manager__test_into_takes_a_table_and_chains() {
    let cx = Cx::arel().await;
    // `im.into(table)` returns the manager: `INSERT INTO "users"`
    let q = loco_orm::raw::insert_values("users");
    check_node_sql("L151", &compiled(&cx, &q));
}

#[tokio::test]
async fn arel__insert_manager__test_insert_is_chainable() {
    let cx = Cx::arel().await;
    // `im.insert([[table["id"], 1]])` returns the manager
    let q = loco_orm::raw::insert_values("users")
        .columns(["id"])
        .row([loco_orm::raw::InsertValue::literal("1")]);
    check_node_sql("L144", &compiled(&cx, &q));
}

#[tokio::test]
async fn arel__insert_manager__test_into_converts_to_sql() {
    let cx = Cx::arel().await;
    // `im.into table`
    let q = loco_orm::raw::insert_values("users");
    check_subject_sql(1, &Sql::of(&q, cx.db().dialect()));
    check("L158", &Sql::of(&q, cx.db().dialect()).statements[0]);
}

#[tokio::test]
async fn arel__insert_manager__test_columns_converts_to_sql() {
    let cx = Cx::arel().await;
    // `im.columns << table[:id]`
    let q = loco_orm::raw::insert_values("users").columns(["id"]);
    check_subject_sql(1, &Sql::of(&q, cx.db().dialect()));
    check("L170", &Sql::of(&q, cx.db().dialect()).statements[0]);
}

#[tokio::test]
async fn arel__insert_manager__test_values_converts_to_sql() {
    let cx = Cx::arel().await;
    // `im.values = Nodes::ValuesList.new([[1], [2]])`
    let q = loco_orm::raw::insert_values("users")
        .row([loco_orm::raw::InsertValue::literal("1")])
        .row([loco_orm::raw::InsertValue::literal("2")]);
    check_subject_sql(1, &Sql::of(&q, cx.db().dialect()));
    check("L183", &Sql::of(&q, cx.db().dialect()).statements[0]);
}

#[tokio::test]
async fn arel__insert_manager__test_select_accepts_a_select_query_in_place_of_a_values_clause() {
    let cx = Cx::arel().await;
    // `im.select(select_manager)` in place of a values list
    let sub = loco_orm::raw::select_text()
        .project("1")
        .project("\"aaron\"");
    let q = loco_orm::raw::insert_values("users")
        .columns(["id", "name"])
        .select_sql(&sub.to_sql());
    check_subject_sql(1, &Sql::of(&q, cx.db().dialect()));
    check("L229", &Sql::of(&q, cx.db().dialect()).statements[0]);
}

#[tokio::test]
async fn arel__insert_manager__test_insert_inserts_false() {
    let cx = Cx::arel().await;
    // `im.insert [[table[:bool], false]]`
    let q = loco_orm::raw::insert_values("users")
        .columns(["bool"])
        .row([loco_orm::raw::InsertValue::abstract_bool(false)]);
    check_subject_sql(1, &Sql::of(&q, cx.db().dialect()));
    check("L84", &Sql::of(&q, cx.db().dialect()).statements[0]);
}

#[tokio::test]
async fn arel__insert_manager__test_insert_inserts_null() {
    let cx = Cx::arel().await;
    // `manager.insert [[table[:id], nil]]`
    let q = loco_orm::raw::insert_values("users")
        .columns(["id"])
        .row([loco_orm::raw::InsertValue::literal("NULL")]);
    check_sql("L93", &compiled(&cx, &q));
}
