//! `adapters/postgresql/optimizer_hints_test.rb` (`optimizer-hints`, D3771): `optimizer_hints`
//! writes `/*+ .. */` right after `SELECT`, sanitized as a SQL comment; a count over a window
//! carries the hints on the counting select; `unscope(:optimizer_hints)` drops them; `or` keeps
//! the receiver's hints and drops the argument's.
//!
//! Rails defines the class only when the server has `pg_hint_plan` (`supports_optimizer_hints?`):
//! the trace was recorded on PostgreSQL 18 with the extension preloaded (D3770), so the rows run on
//! that server ([`Cx::pg18`], `ORM_PG18_URL`) and stop with a skip when it is not configured.
//!
//! `test_optimizer_hints` and the first block of `test_optimizer_hints_is_sanitized` fail in Rails
//! itself on the pinned minitest 6: `assert_includes posts.explain, ..` asks the
//! `ExplainProxy` to `respond_to?(:include?)`, which it does not (the plan it prints does say
//! `Seq Scan on posts`). The SQL the block sent is still recorded and is what these rows compare;
//! the sanitizer's second block never ran in Rails, so it is compared with Rails' own
//! `sanitize_as_sql_comment` instead.
use loco_orm::{raw, Clause};
use loco_orm_conformance::models::Post;
use loco_orm_conformance::oracle::{check_match, pg18_missing, rails_skipped};
use loco_orm_conformance::prelude::*;

/// `fixtures :posts` and `setup`: `enable_extension!("pg_hint_plan")`.
async fn setup() -> Cx {
    let cx = Cx::pg18(&["posts"]).await;
    raw::execute(r#"CREATE EXTENSION IF NOT EXISTS "pg_hint_plan""#)
        .run()
        .on(cx.db())
        .await
        .unwrap_or_else(|e| panic!("enable_extension!: {e}"));
    cx
}

/// `Post.optimizer_hints(hint).select(:id).where(author_id: [0, 1]).explain`: the statement
/// goes out, then its `EXPLAIN`, whose plan follows the hint: `assert_includes posts.explain,
/// "Seq Scan on posts"`.
async fn hinted_explain(cx: &Cx, hint: &'static str) -> Sql {
    let (plan, sql) = capture(
        Post::query()
            .optimizer_hints(hint)
            .filter(Post::author_id.in_list([0_i64, 1]))
            .select(Post::id)
            .explain()
            .on(cx.db()),
    )
    .await;
    let plan = plan.unwrap_or_else(|e| panic!("explain: {e}")).to_string();
    if !plan.contains("Seq Scan on posts") {
        panic!("the hint did not reach the planner: {plan}");
    }
    sql
}

#[tokio::test]
async fn adapters__postgresql__optimizer_hints__test_optimizer_hints() {
    if rails_skipped() || pg18_missing() {
        return;
    }
    let cx = setup().await;
    let sql = hinted_explain(&cx, "SeqScan(posts)").await;
    check_sql("L15", &sql);
}

#[tokio::test]
async fn adapters__postgresql__optimizer_hints__test_optimizer_hints_with_count_subquery() {
    if rails_skipped() || pg18_missing() {
        return;
    }
    let cx = setup().await;
    let (count, sql) = capture(
        Post::query()
            .optimizer_hints("SeqScan(posts)")
            .filter(Post::author_id.in_list([0_i64, 1]))
            .limit(5)
            .select(Post::id)
            .count_values()
            .on(cx.db()),
    )
    .await;
    // `posts.select(:id)...count` counts the selected column (`COUNT(count_column)`).
    let count = count.unwrap_or_else(|e| panic!("count: {e}"));
    // Rails asserts the pattern; its derived table and column have other alias names than ours.
    let [statement] = &sql.statements[..] else {
        panic!("one count, one statement: {:?}", sql.statements);
    };
    check_match("L23", statement, r"\ASELECT /\*\+ SeqScan\(posts\) \*/");
    check("L23/0:assert_equal", &count);
}

#[tokio::test]
async fn adapters__postgresql__optimizer_hints__test_optimizer_hints_is_sanitized() {
    if rails_skipped() || pg18_missing() {
        return;
    }
    let cx = setup().await;
    // `optimizer_hints("/*+ SeqScan(posts) */")`: the comment's own delimiters are stripped.
    let sql = hinted_explain(&cx, "/*+ SeqScan(posts) */").await;
    check_sql("L31", &sql);
    // The second block, which Rails did not reach. Its pattern (`/*+  "posts".*,  */`) is older than
    // the pinned `sanitize_as_sql_comment`, which strips the surrounding delimiters once and splits
    // each inner one with a space: the text below is what that method returns for this hint.
    let (first, sql) = capture(
        Post::query()
            .optimizer_hints("**// \"posts\".*, //**")
            .filter(Post::author_id.in_list([0_i64, 1]))
            .select(Post::id)
            .first()
            .on(cx.db()),
    )
    .await;
    assert_eq!(first.unwrap(), Some(Id::new(1)));
    let sent = sql.statements.join("\n");
    assert!(
        sent.starts_with(r#"SELECT /*+ ** // "posts".*, // ** */ "posts"."id""#),
        "{sent}"
    );
}

#[tokio::test]
async fn adapters__postgresql__optimizer_hints__test_optimizer_hints_with_unscope() {
    if rails_skipped() || pg18_missing() {
        return;
    }
    let cx = setup().await;
    let (rows, sql) = capture(
        Post::query()
            .optimizer_hints("/*+ SeqScan(posts) */")
            .filter(Post::author_id.in_list([0_i64, 1]))
            .unscope(Clause::OptimizerHints)
            .select(Post::id)
            .all()
            .on(cx.db()),
    )
    .await;
    rows.unwrap_or_else(|e| panic!("load: {e}"));
    check_sql("L45", &sql);
    check_match(
        "L45",
        &sql.statements.join("\n"),
        r#"\ASELECT "posts"\."id""#,
    );
}

#[tokio::test]
async fn adapters__postgresql__optimizer_hints__test_optimizer_hints_with_or() {
    if rails_skipped() || pg18_missing() {
        return;
    }
    let cx = setup().await;
    // `Post.optimizer_hints("SeqScan(posts)").or(Post.all).load`.
    let (rows, sql) = capture(
        Post::query()
            .optimizer_hints("SeqScan(posts)")
            .or(Post::query())
            .all()
            .on(cx.db()),
    )
    .await;
    rows.unwrap_or_else(|e| panic!("load: {e}"));
    check_match(
        "L53",
        &sql.statements.join("\n"),
        r"\ASELECT /\*\+ SeqScan\(posts\) \*/",
    );

    // The argument's hints are not taken: only the receiver's are written.
    let (rows, sql) = capture(
        Post::query()
            .optimizer_hints("SeqScan(posts)")
            .or(Post::query().optimizer_hints("IndexScan(posts)"))
            .all()
            .on(cx.db()),
    )
    .await;
    rows.unwrap_or_else(|e| panic!("load: {e}"));
    check("L60", &i64::try_from(sql.statements.len()).unwrap());
    let first = sql.statements.first().cloned().unwrap_or_default();
    check_match("L61", &first, r"/\*\+ SeqScan\(posts\) \*/");
    check_match("L62", &first, r"/\*\+ IndexScan\(posts\) \*/");

    let (rows, sql) = capture(
        Post::query()
            .or(Post::query().optimizer_hints("IndexScan(posts)"))
            .all()
            .on(cx.db()),
    )
    .await;
    rows.unwrap_or_else(|e| panic!("load: {e}"));
    check("L67", &i64::try_from(sql.statements.len()).unwrap());
    let first = sql.statements.first().cloned().unwrap_or_default();
    check_match("L68", &first, r"/\*\+ IndexScan\(posts\) \*/");
}
