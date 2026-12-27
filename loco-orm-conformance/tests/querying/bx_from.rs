//! Unit BX (D236): rows that read from a derived table (`Model.from(relation, "table")`).
//!
//! The `from` is a query of the same model (`Query::from_query`); a join and a bind inside it
//! keep their place among the binds of the outer statement.

use loco_orm_conformance::ar::ij::Author;
use loco_orm_conformance::prelude::*;

/// `bind_parameter_test.rb`'s `fixtures :topics, :authors, :author_addresses, :posts`.
const FIXTURES: &[&str] = &["topics", "authors", "author_addresses", "posts"];

/// `Author.from(Author.joins(:thinking_posts).where(name: "David"), "authors").where(id: 1)`:
/// the join's `title = ?`, the subquery's `name = ?` and the outer `id = ?` bind in that order.
#[tokio::test]
async fn bind_parameter__test_bind_from_join_in_subquery() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let subquery = Author::query()
        .joins(Author::thinking_posts)
        .filter(Author::name.eq("David"));
    let scope = Author::query()
        .from_query(subquery)
        .filter(Author::id.eq(Id::<Author>::new(1)));
    let count = scope.count().on(&tx).await;
    check("L134", &count.unwrap());
}

/// `alias_attribute :description, :desc` over `test_with_keyword_column_name`.
#[model(
    table_name = "test_with_keyword_column_name",
    alias_attribute(description = "desc")
)]
pub struct Described {
    pub id: Id<Described>,
    pub desc: Option<String>,
}

/// `klass.select(:description).from(klass.all)` and the `reselect` spelling: the alias is written as its
/// column, and the column is quoted (`desc` is a keyword) inside and outside the derived table.
#[tokio::test]
async fn relation__test_selecting_aliased_attribute_quotes_column_name_when_from_is_used() {
    let cx = Cx::new(&["posts"]).await;
    let tx = cx.tx().await;
    Described::new()
        .set(Described::description, "foo")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let selected = Described::query()
        .from_query(Described::query())
        .select(Described::description)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L325", &selected);
    let reselected = Described::query()
        .from_query(Described::query())
        .reselect(Described::description)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L326", &reselected);
}

// ---- explain_test.rb: `exec_explain` over stubbed query plans ----------------------------------

/// `base.exec_explain(queries)` with `explain` stubbed to answer `plans` in turn.
fn explained(
    dialect: loco_orm::Dialect,
    queries: &[(&str, Vec<loco_orm::ExplainBind>)],
    plans: &[&str],
    stub: impl Fn(&str) -> String,
) -> String {
    let owned: Vec<(String, Vec<loco_orm::ExplainBind>)> = queries
        .iter()
        .map(|(sql, binds)| ((*sql).to_owned(), binds.clone()))
        .collect();
    let mut called = 0;
    loco_orm::exec_explain(dialect, &owned, |sql, _| {
        let plan = plans
            .get(called)
            .map_or_else(|| stub(sql), |p| (*p).to_owned());
        called += 1;
        plan
    })
}

#[tokio::test]
async fn explain__test_exec_explain_with_no_binds() {
    let cx = Cx::new(&["cars"]).await;
    let queries = [("foo", Vec::new()), ("bar", Vec::new())];
    let text = explained(loco_dialect(cx.dialect()), &queries, &[], |sql| {
        format!("query plan {sql}")
    });
    check("L135", &text);
}

#[tokio::test]
async fn explain__test_exec_explain_with_binds() {
    let cx = Cx::new(&["cars"]).await;
    let queries = [
        (
            "foo",
            vec![loco_orm::ExplainBind::new("wadus", loco_orm::Value::I32(1))],
        ),
        (
            "bar",
            vec![loco_orm::ExplainBind::new(
                "chaflan",
                loco_orm::Value::I32(2),
            )],
        ),
    ];
    let text = explained(
        loco_dialect(cx.dialect()),
        &queries,
        &["query plan foo\n", "query plan bar\n"],
        |_| String::new(),
    );
    check("L152", &text);
}

/// The dialect of this run as loco-orm names it.
const fn loco_dialect(oracle: loco_orm_conformance::oracle::Dialect) -> loco_orm::Dialect {
    match oracle {
        loco_orm_conformance::oracle::Dialect::Sqlite => loco_orm::Dialect::Sqlite,
        loco_orm_conformance::oracle::Dialect::Postgres => loco_orm::Dialect::Postgres,
    }
}
