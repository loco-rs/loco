//! `arel` rows that assert equality or state of Arel node objects (D3057): the table-equality rows, the
//! update-manager `set` chain, the select-manager `distinct_on` rows. A Rails assertion on a node is judged on
//! the SQL it compiles to (`check_node_sql`, D3044); equality of two tables is the equality of two queries that read them.
use std::collections::HashSet;

use loco_orm_conformance::arel::User;
use loco_orm_conformance::oracle::{check_node_sql, check_passes};
use loco_orm_conformance::prelude::*;
use loco_orm_conformance::sql::Renders;

loco_orm::alias!(
    /// `users` read as `zomg` (`Table.new(:users, as: "zomg")`).
    pub UsersZomg = User as "zomg"
);
loco_orm::alias!(
    /// `users` read as `zomg2`.
    pub UsersZomg2 = User as "zomg2"
);

/// A query that reads `users` through the alias `A`; two of them are compared by `Query`'s own `==` and `Hash`.
fn through<A: loco_orm::TableAlias<Model = User>>() -> impl Renders + Eq + std::hash::Hash {
    User::query()
        .join_as::<A, _, _>(User::id.eq(A::col(User::id)))
        .select(User::id)
}

/// `[a, b].uniq.size`.
fn uniq<T: Eq + std::hash::Hash>(a: T, b: T) -> usize {
    HashSet::from([a, b]).len()
}

#[tokio::test]
async fn arel__table__test_equality_is_equal_with_equal_ivars() {
    let _cx = Cx::arel().await;
    // `[Table.new(:users, as: "zomg"), Table.new(:users, as: "zomg")].uniq.size`
    check(
        "L195",
        &uniq(through::<UsersZomg>(), through::<UsersZomg>()),
    );
}

#[tokio::test]
async fn arel__table__test_equality_is_not_equal_with_different_ivars() {
    let cx = Cx::arel().await;
    // `as: "zomg"` and `as: "zomg2"`: two aliases are two types, which `==` does not take, so the statements are
    // compared.
    let dialect = cx.db().dialect();
    let text = |q: &dyn Renders| q.render(dialect).unwrap().0;
    check(
        "L202",
        &uniq(
            text(&through::<UsersZomg>()),
            text(&through::<UsersZomg2>()),
        ),
    );
}

#[tokio::test]
async fn arel__update_manager__test_set_chains() {
    let cx = Cx::arel().await;
    // `um.set([[table[:id], 1], [table[:name], "hello"]])` returns the manager itself, which has no table: Rails
    // raises `UnsupportedVisitError` compiling it, and so does an `UPDATE` with no table (nothing is sent).
    let q = loco_orm::raw::update("").set_sql("\"name\" = 'hello'");
    check_node_sql("L106", &Sql::try_of(&q, cx.db().dialect()));
}

#[tokio::test]
async fn arel__select_manager__test_distinct_on_sets_the_quantifier() {
    let cx = Cx::arel().await;
    let dialect = cx.db().dialect();
    // `manager.distinct_on(table["id"])`: PostgreSQL only (SQLite answers `Unsupported`, Rails `NotImplementedError`).
    let on = User::query().distinct_on(User::id);
    let q = on.clone().select(User::id);
    if dialect == loco_orm::Dialect::Postgres {
        check_node_sql("L1200", &Sql::of(&q, dialect));
    }
    // `manager.distinct_on(false)`: the same query without its quantifier
    let plain = Sql::of(&on.unscope(Clause::Distinct).select(User::id), dialect);
    check_passes(
        "L1203",
        !plain.statements[0].contains("DISTINCT") && refused_on_sqlite(&q),
    );
}

/// SQLite has no `DISTINCT ON`: the statement is refused, not sent without it.
fn refused_on_sqlite(q: &impl loco_orm_conformance::sql::Renders) -> bool {
    let refused = q.render(loco_orm::Dialect::Sqlite).map(|_| ());
    matches!(refused, Err(Error::Unsupported { .. }))
}

/// The statement up to its select list: Rails' manager names no column and no table.
fn head(mut sql: Sql) -> Sql {
    for statement in &mut sql.statements {
        let list = statement.find(" \"users\".\"id\" FROM").expect("a list");
        statement.truncate(list);
    }
    sql
}

#[tokio::test]
async fn arel__select_manager__test_distinct_on_chains() {
    let cx = Cx::arel().await;
    let dialect = cx.db().dialect();
    let on = User::query().distinct_on(User::id);
    let q = on.clone().select(User::id);
    if dialect == loco_orm::Dialect::Postgres {
        check_node_sql("L1210", &head(Sql::of(&q, dialect)));
    }
    // `manager.distinct_on(false)` returns the manager, now a plain `SELECT`
    let plain = Sql::of(&on.unscope(Clause::Distinct).select(User::id), dialect);
    check_node_sql("L1211#0", &head(plain));
    check_held("L1211#0", &["assert_equal"], refused_on_sqlite(&q));
}
