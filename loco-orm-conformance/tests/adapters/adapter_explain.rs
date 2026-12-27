//! `adapters/postgresql/explain_test.rb` and `adapters/sqlite3/explain_test.rb` (`na(R13)`
//! re-triaged to `port`): `relation.explain` and `relation.includes(..).explain`, with the options
//! of `explain(:analyze, :buffers)`.
//!
//! `explain` collects what the read sent (a [`ExplainRegistry`] on the `Db`, SPEC §7.8) and sends
//! each statement as `EXPLAIN`. The binds are named by position, `$1`, where Rails names the
//! column (`[["id", 1]]`): the patterns accept the bind as either.
use std::sync::Arc;

use loco_orm::{explain_collected_with, ExplainOptions, ExplainRegistry};
use loco_orm_conformance::ar::assoc::Author;
use loco_orm_conformance::oracle::{check_match, rails_skipped};
use loco_orm_conformance::prelude::*;

const FIXTURES: &[&str] = &["authors", "author_addresses"];

/// `Author.where(id: 1).includes(:posts).explain(*options)`: the statements the load sent, each
/// `EXPLAIN`ed. `Query::explain` explains the query alone, so the test collects the statements itself.
async fn eager_explain(cx: &Cx, tx: &Transaction<'_>, options: &ExplainOptions) -> String {
    let registry = Arc::new(ExplainRegistry::new());
    cx.db().collect_explainable(&registry);
    registry.set_collect(true);
    Author::filter(Author::id.eq(Id::new(1)))
        .includes(Author::posts)
        .all()
        .on(tx)
        .await
        .unwrap_or_else(|e| panic!("load: {e}"));
    registry.set_collect(false);
    explain_collected_with(&registry, options)
        .on(tx)
        .await
        .unwrap_or_else(|e| panic!("explain: {e}"))
}

async fn plain_explain(tx: &Transaction<'_>, options: &ExplainOptions) -> String {
    Author::filter(Author::id.eq(Id::new(1)))
        .explain_with(options)
        .on(tx)
        .await
        .unwrap_or_else(|e| panic!("explain: {e}"))
}

/// `"authors"."id" = $1 [["id", 1]]` or the literal `1`, for a bound `id`.
fn bind(table: &str, column: &str, ph: &str) -> String {
    // The statement's placeholder (`$1` on PostgreSQL, `?` on SQLite); the bind is named `$1`.
    format!(r#""{table}"\."{column}" = (?:\{ph} \[\["(?:{column}|\$1)", 1\]\]|1)"#)
}

fn authors(prefix: &str, ph: &str) -> String {
    format!(
        r#"{prefix} SELECT .* FROM "authors" WHERE {}"#,
        bind("authors", "id", ph)
    )
}

fn posts(prefix: &str, ph: &str) -> String {
    format!(
        r#"{prefix} SELECT .* FROM "posts" WHERE {}"#,
        bind("posts", "author_id", ph)
    )
}

// ---- PostgreSQL ---------------------------------------------------------------------------

#[tokio::test]
async fn adapters__postgresql__explain__test_explain_for_one_query() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let explain = plain_explain(&tx, &ExplainOptions::new()).await;
    check_match("L12", &explain, &authors("EXPLAIN", "$1"));
    check_match("L13", &explain, "QUERY PLAN");
}

#[tokio::test]
async fn adapters__postgresql__explain__test_explain_with_eager_loading() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let explain = eager_explain(&cx, &tx, &ExplainOptions::new()).await;
    check_match("L18", &explain, "QUERY PLAN");
    check_match("L19", &explain, &authors("EXPLAIN", "$1"));
    check_match("L20", &explain, &posts("EXPLAIN", "$1"));
}

#[tokio::test]
async fn adapters__postgresql__explain__test_explain_with_options_as_symbols() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let explain = plain_explain(&tx, &ExplainOptions::new().analyze().buffers()).await;
    check_match(
        "L25",
        &explain,
        &authors(r"EXPLAIN \(ANALYZE, BUFFERS\)", "$1"),
    );
    check_match("L26", &explain, "QUERY PLAN");
}

#[tokio::test]
async fn adapters__postgresql__explain__test_explain_with_options_as_strings() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let options = ExplainOptions::new()
        .word("VERBOSE")
        .word("ANALYZE")
        .word("FORMAT JSON");
    let explain = plain_explain(&tx, &options).await;
    check_match(
        "L31",
        &explain,
        &authors(r"EXPLAIN \(VERBOSE, ANALYZE, FORMAT JSON\)", "$1"),
    );
    check_match("L32", &explain, "QUERY PLAN");
}

#[tokio::test]
async fn adapters__postgresql__explain__test_explain_options_with_eager_loading() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let explain = eager_explain(&cx, &tx, &ExplainOptions::new().analyze()).await;
    check_match("L37", &explain, "QUERY PLAN");
    check_match("L38", &explain, &authors(r"EXPLAIN \(ANALYZE\)", "$1"));
    check_match("L39", &explain, &posts(r"EXPLAIN \(ANALYZE\)", "$1"));
}

// ---- SQLite ---------------------------------------------------------------------------------

#[tokio::test]
async fn adapters__sqlite3__explain__test_explain_for_one_query() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let explain = plain_explain(&tx, &ExplainOptions::new()).await;
    check_match("L12", &explain, &authors("EXPLAIN for:", "?"));
    check_match(
        "L13",
        &explain,
        r"(SEARCH )?(TABLE )?authors USING (INTEGER )?PRIMARY KEY",
    );
}

#[tokio::test]
async fn adapters__sqlite3__explain__test_explain_with_eager_loading() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let explain = eager_explain(&cx, &tx, &ExplainOptions::new()).await;
    check_match("L18", &explain, &authors("EXPLAIN for:", "?"));
    check_match(
        "L19",
        &explain,
        r"(SEARCH )?(TABLE )?authors USING (INTEGER )?PRIMARY KEY",
    );
    check_match("L20", &explain, &posts("EXPLAIN for:", "?"));
    check_match("L21", &explain, r"(SEARCH |(SCAN )?(TABLE ))posts");
}
