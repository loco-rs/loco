//! `arel` rows that assert equality or state of Arel node objects (D3057): the table-equality rows, the
//! update-manager `set` chain, the select-manager `distinct_on` rows. A Rails assertion on a node is judged on
//! the SQL it compiles to (`check_node_sql`, D3044); equality of two tables is the equality of what each renders.
use std::collections::HashSet;

use loco_orm_conformance::arel::User;
use loco_orm_conformance::oracle::{check_node_sql, check_passes};
use loco_orm_conformance::prelude::*;

loco_orm::alias!(
    /// `users` read as `zomg` (`Table.new(:users, as: "zomg")`).
    pub UsersZomg = User as "zomg"
);
loco_orm::alias!(
    /// `users` read as `zomg2`.
    pub UsersZomg2 = User as "zomg2"
);

/// The statement of a query that reads `users` through the alias `A`.
fn through<A: loco_orm::TableAlias<Model = User>>(dialect: loco_orm::Dialect) -> String {
    let q = User::query()
        .join_as::<A, _, _>(User::id.eq(A::col(User::id)))
        .select(User::id);
    Sql::of(&q, dialect).statements[0].clone()
}

#[tokio::test]
async fn arel__table__test_equality_is_equal_with_equal_ivars() {
    let cx = Cx::arel().await;
    // `[Table.new(:users, as: "zomg"), Table.new(:users, as: "zomg")].uniq.size`
    let dialect = cx.db().dialect();
    let tables: HashSet<String> = [through::<UsersZomg>(dialect), through::<UsersZomg>(dialect)]
        .into_iter()
        .collect();
    check("L195", &tables.len());
}

#[tokio::test]
async fn arel__table__test_equality_is_not_equal_with_different_ivars() {
    let cx = Cx::arel().await;
    // `as: "zomg"` and `as: "zomg2"`
    let dialect = cx.db().dialect();
    let tables: HashSet<String> = [
        through::<UsersZomg>(dialect),
        through::<UsersZomg2>(dialect),
    ]
    .into_iter()
    .collect();
    check("L202", &tables.len());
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
