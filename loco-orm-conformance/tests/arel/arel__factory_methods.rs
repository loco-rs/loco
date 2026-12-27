//! `arel/factory_methods_test.rb`: the nodes the factory methods build, compared by the whole compiled SQL XK
//! recorded for them (`observed: node_sql`). Rows whose node Rails cannot compile (`create_join`, `grouping`,
//! `create_on`, ...) are Ruby-only (D3526).

use loco_orm_conformance::arel::User;
use loco_orm_conformance::prelude::*;

/// `users` with the `active` column the factory rows name (the statement is only compiled).
#[model(table_name = "users")]
pub struct ActiveUser {
    pub id: Id<ActiveUser>,
    pub active: i64,
}

#[tokio::test]
async fn arel__factory_methods__test_create_true() {
    let cx = Cx::arel().await;
    // `@factory.create_true`: `TRUE`
    let q = User::filter(loco_orm::Cond::<User>::always()).select(User::id);
    check_node_sql("L54", &Sql::of(&q, cx.db().dialect()));
}

#[tokio::test]
async fn arel__factory_methods__test_create_false() {
    let cx = Cx::arel().await;
    // `@factory.create_false`: `FALSE`
    let q = User::filter(loco_orm::Cond::<User>::never()).select(User::id);
    check_node_sql("L59", &Sql::of(&q, cx.db().dialect()));
}

#[tokio::test]
async fn arel__factory_methods__test_lower() {
    let cx = Cx::arel().await;
    // `@factory.lower :one`: `LOWER('one')`
    let q = loco_orm::sql::select(loco_orm::sql::lower(loco_orm::sql::val("one".to_owned())));
    let text = q.to_sql_inline(cx.db().dialect()).unwrap();
    let text = loco_orm_conformance::sql::SqlText(text);
    check_node_sql("L64", &Sql::of(&text, cx.db().dialect()));
}

#[tokio::test]
async fn arel__factory_methods__test_coalesce() {
    let cx = Cx::arel().await;
    // `@factory.coalesce users[:active], 0`
    let q = ActiveUser::query().select(loco_orm::sql::coalesce(ActiveUser::active, 0_i64));
    check_node_sql("L73", &Sql::of(&q, cx.db().dialect()));
}

#[tokio::test]
async fn arel__factory_methods__test_cast() {
    let _cx = Cx::arel().await;
    // `@factory.cast users[:active], "boolean"`: `CAST("users"."active" AS boolean)`
    let q = ActiveUser::query().select(loco_orm::sql::cast::<bool, _>(ActiveUser::active));
    check_node_sql("L82", &Sql::of(&q, loco_orm::error::Dialect::Postgres));
}
