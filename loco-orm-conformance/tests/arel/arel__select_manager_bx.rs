//! `arel/select_manager_test.rb`, units BX (D236) and MS (D247): the rows that read from a
//! subselect under an alias, compared through the `derived-alias-names` reason.
//! `can make a subselect` is `Query::<Foo>::derived(Zomg::query().select(..))`;
//! `from should support any ast` is `Query::<Omg>::derived(User::query().select(<every column>))`.
//! The join row is `User::query().join_derived::<Counts, ..>(<grouped select>, Counts::user_id.eq(10))`.

use loco_orm::model;
use loco_orm_conformance::arel::User;
use loco_orm_conformance::prelude::*;

/// `zomg(name)`: `SELECT * FROM zomg` of the test.
#[model(table_name = "zomg", primary_key = none)]
pub struct Zomg {
    pub name: Option<String>,
}

/// The derived table `foo` of `manager.as(Arel.sql("foo"))`: one column, `name`.
#[model(table_name = "foo", primary_key = none)]
pub struct Foo {
    pub name: Option<String>,
}

#[tokio::test]
async fn arel__select_manager__test_backwards_compatibility_as_can_make_a_subselect() {
    let cx = Cx::arel().await;
    // `SELECT name FROM (SELECT * FROM zomg) foo`
    let q = Query::<Foo>::derived(Zomg::query().select(Zomg::name)).select(Foo::name);
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L71", &sql);
}

/// The derived table `omg` of `manager2.as(Arel.sql("omg"))`: `SELECT * FROM "users"` read under an
/// alias, whose one outer column is `lol`. Its fields are the types of the `users` columns in order
/// (the inner select lists them, which is Rails' `*`); `lol` stands where `name` is.
#[model(table_name = "omg", primary_key = none)]
pub struct Omg {
    pub id: Id<User>,
    pub lol: Option<String>,
    #[column(name = "bool")]
    pub bool_: Option<bool>,
    #[timestamp(none)]
    pub created_at: Option<Date>,
    pub karma: Option<i64>,
    pub income: Option<Decimal>,
    pub first_name: Option<String>,
    pub last_name: Option<String>,
    pub age: Option<i64>,
    pub nickname: Option<String>,
    pub active: Option<bool>,
}

#[tokio::test]
async fn arel__select_manager__test_backwards_compatibility_from_should_support_any_ast() {
    let cx = Cx::arel().await;
    // `SELECT lol FROM (SELECT * FROM "users") omg`
    let q = Query::<Omg>::derived(User::query().select((
        User::id,
        User::name,
        User::bool_,
        User::created_at,
        User::karma,
        User::income,
        User::first_name,
        User::last_name,
        User::age,
        User::nickname,
        User::active,
    )))
    .select(Omg::lol);
    // The `omg` table has no `lol` column in the database either (Arel's test only compiles): the
    // statement is compiled and captured, its execution error is not what Arel's test is about.
    let (_rows, sql) = capture(q.all().on(cx.db())).await;
    check_sql("L98", &sql);
}

/// `comments` read by its `user_id` (the grouped subselect of the join test).
#[model(table_name = "comments", primary_key = none)]
pub struct UserComment {
    pub user_id: Option<i64>,
}

/// The derived table `counts` of the join test: the grouped `user_id` and its `count`.
#[model(table_name = "counts", primary_key = none)]
pub struct Counts {
    pub user_id: Option<i64>,
    #[column(name = "count")]
    pub total: i64,
}

#[tokio::test]
async fn arel__select_manager__test_joins_can_have_a_non_table_alias_as_relation_name() {
    let cx = Cx::arel().await;
    // `users INNER JOIN (SELECT comments.user_id, COUNT(comments.user_id) FROM comments
    //  GROUP BY comments.user_id) counts ON counts.user_id = 10`
    let counts = UserComment::query().group(UserComment::user_id).select((
        UserComment::user_id.as_(Counts::user_id),
        count_of(UserComment::user_id).as_(Counts::total),
    ));
    let q = User::query()
        .join_derived::<Counts, _, _, _>(counts, Counts::user_id.eq(10_i64))
        .select(User::id);
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L663", &sql);
}
