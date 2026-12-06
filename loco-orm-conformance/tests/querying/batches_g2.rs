//! `batches_test.rb`, unit G2 (D188): the `find_each` / `find_in_batches` rows, the
//! `any column as primary key` rows, the `limit` rows and the zero-batch rows.
//!
//! Rails' `find_in_batches(start:, finish:)` is `in_batches(load: true)` yielding `to_a`, so
//! the rows that pass a bound walk `in_batches(..).load(true)`. The composite-key rows are
//! gapped (`persistence-composite-key`).

use loco_orm_conformance::ar::assoc::g2::PostSlice;
use loco_orm_conformance::ar::assoc::l1::StampedDeveloper;
use loco_orm_conformance::ar::assoc::q6::Subscriber;
use loco_orm_conformance::models::Post;
use loco_orm_conformance::oracle::{known_gap, Dialect as OracleDialect};
use loco_orm_conformance::prelude::*;

/// `fixtures :posts, :subscribers, :developers, :cpk_orders`; the composite-key orders are not
/// modelled.
const FIXTURES: &[&str] = &["posts", "subscribers", "developers"];

/// A row whose Rails test needs something loco-orm lacks: the port stops on both dialects.
fn gap(slug: &str) -> bool {
    known_gap(OracleDialect::Sqlite, slug) || known_gap(OracleDialect::Postgres, slug)
}

/// Statements the walk sent inside the capture window.
fn sent(sql: &Sql) -> usize {
    sql.statements.len()
}

/// `assert_queries_match(/ORDER BY "posts"."id"/i)`: `None` when a statement matches.
fn ordered_by_id(sql: &Sql, tail: &str) -> Option<String> {
    let want = format!(r#"ORDER BY "posts"."id"{tail}"#).to_lowercase();
    if sql
        .statements
        .iter()
        .any(|s| s.to_lowercase().contains(&want))
    {
        None
    } else {
        Some("no statement matched".to_owned())
    }
}

/// `@total = Post.count`, taken outside the counted window.
async fn total(tx: &Transaction<'_>) -> u64 {
    u64::try_from(Post::query().count(tx).await.unwrap()).unwrap()
}

#[tokio::test]
async fn batches__test_each_should_execute_one_query_per_batch() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (walked, sql) = capture(Post::query().find_each(1, &tx, async |_| Ok(()))).await;
    walked.unwrap();
    check("L19", &sent(&sql));
}

#[tokio::test]
async fn batches__test_each_should_not_return_query_chain_and_execute_only_one_query() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `find_each` answers the number of rows handed over, never a relation to chain on, so
    // the recorded `assert_nil result` has no value to compare; the one statement is checked.
    let (walked, sql) = capture(Post::query().find_each(100_000, &tx, async |_| Ok(()))).await;
    walked.unwrap();
    check("L27", &sent(&sql));
}

#[tokio::test]
async fn batches__test_each_should_execute_if_id_is_in_select() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `select("id, title, type")`: a model of those three columns.
    let (walked, sql) = capture(PostSlice::query().find_each(2, &tx, async |_| Ok(()))).await;
    walked.unwrap();
    check("L66", &sent(&sql));
}

#[tokio::test]
async fn batches__test_find_each_should_honor_limit_if_passed_a_block() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let limit = total(&tx).await - 1;
    let mut seen = 0_u64;
    Post::query()
        .limit(limit)
        .find_each(1000, &tx, async |_| {
            seen += 1;
            Ok(())
        })
        .await
        .unwrap();
    check("L81", &seen);
}

#[tokio::test]
async fn batches__test_find_each_should_honor_limit_if_no_block_is_passed() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let limit = total(&tx).await - 1;
    // The enumerator form: collect every row, then walk them.
    let mut rows = Vec::new();
    Post::query()
        .limit(limit)
        .find_each(1000, &tx, async |post| {
            rows.push(post);
            Ok(())
        })
        .await
        .unwrap();
    let mut seen = 0_u64;
    for _ in &rows {
        seen += 1;
    }
    check("L92", &seen);
}

#[tokio::test]
async fn batches__test_logger_not_required() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // There is no logger to unset; the ordered walk (whose order is dropped) must not fail.
    let walked = Post::query()
        .order_by(Post::legacy_comments_count.desc())
        .find_each(1000, &tx, async |_| Ok(()))
        .await;
    check("L109", &walked.as_ref().err().map(ToString::to_string));
}

#[tokio::test]
async fn batches__test_find_in_batches_should_return_batches() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (walked, sql) = capture(Post::query().find_in_batches(1, &tx, async |_| Ok(()))).await;
    walked.unwrap();
    check("L117", &sent(&sql));
}

#[tokio::test]
async fn batches__test_find_in_batches_should_end_at_the_finish_option() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (walked, sql) = capture(
        Post::query()
            .in_batches(1)
            .load(true)
            .finish(5)
            .each(&tx, async |_| Ok(())),
    )
    .await;
    walked.unwrap();
    check("L135", &sent(&sql));
}

#[tokio::test]
async fn batches__test_find_in_batches_shouldnt_execute_query_unless_needed() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let all = total(&tx).await;
    let (walked, sql) = capture(Post::query().find_in_batches(all, &tx, async |_| Ok(()))).await;
    walked.unwrap();
    check("L144", &sent(&sql));
    let (walked, sql) =
        capture(Post::query().find_in_batches(all + 1, &tx, async |_| Ok(()))).await;
    walked.unwrap();
    check("L148", &sent(&sql));
}

#[tokio::test]
async fn batches__test_find_in_batches_should_quote_batch_order() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (walked, sql) = capture(Post::query().find_in_batches(1, &tx, async |_| Ok(()))).await;
    walked.unwrap();
    check("L154", &ordered_by_id(&sql, ""));
}

#[tokio::test]
async fn batches__test_find_in_batches_should_use_any_column_as_primary_key() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let by_nick = Subscriber::query()
        .order_by(Subscriber::nick)
        .all(&tx)
        .await
        .unwrap();
    let start = by_nick[1].nick.clone();
    // `find_in_batches` is `in_batches(load: true)` yielding each batch's rows.
    let mut nicks: Vec<String> = Vec::new();
    Subscriber::query()
        .in_batches(1)
        .load(true)
        .start(start)
        .each(&tx, async |batch| {
            for row in batch.rows().unwrap_or_default() {
                nicks.push(row.nick.clone());
            }
            Ok(())
        })
        .await
        .unwrap();
    check("L266", &nicks);
}

#[tokio::test]
async fn batches__test_find_in_batches_should_use_any_column_as_primary_key_when_start_is_not_specified(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (walked, sql) =
        capture(Subscriber::query().find_in_batches(1, &tx, async |_| Ok(()))).await;
    walked.unwrap();
    check("L270", &sent(&sql));
}

#[tokio::test]
async fn batches__test_find_in_batches_should_honor_limit_if_passed_a_block() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let limit = total(&tx).await - 1;
    let mut seen = 0_u64;
    Post::query()
        .limit(limit)
        .find_in_batches(1000, &tx, async |batch| {
            seen += batch.len() as u64;
            Ok(())
        })
        .await
        .unwrap();
    check("L299", &seen);
}

#[tokio::test]
async fn batches__test_find_in_batches_should_honor_limit_if_no_block_is_passed() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let limit = total(&tx).await - 1;
    // The enumerator form: collect the batches, then add them up.
    let mut batches: Vec<Vec<Post>> = Vec::new();
    Post::query()
        .limit(limit)
        .find_in_batches(1000, &tx, async |batch| {
            batches.push(batch);
            Ok(())
        })
        .await
        .unwrap();
    let seen: u64 = batches.iter().map(|b| b.len() as u64).sum();
    check("L310", &seen);
}

#[tokio::test]
async fn batches__test_in_batches_touch_all_returns_zero_when_no_batches() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let n = StampedDeveloper::query()
        .none()
        .in_batches(2)
        .touch_all(None, &tx)
        .await;
    check("L408", &n);
}

#[tokio::test]
async fn batches__test_in_batches_delete_all_returns_zero_when_no_batches() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let n = Post::query().none().in_batches(2).delete_all(&tx).await;
    check("L423", &n);
}

#[tokio::test]
async fn batches__test_in_batches_when_loaded_runs_no_queries_when_batching_over_cpk_model() {
    // `Cpk::Order` has a composite primary key; `#[model(key = (a, b))]` is not built.
    if gap("persistence-composite-key") {
        return;
    }
    unreachable!("known gap: persistence-composite-key");
}

#[tokio::test]
async fn batches__test_in_batches_should_use_any_column_as_primary_key() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let by_nick = Subscriber::query()
        .order_by(Subscriber::nick)
        .all(&tx)
        .await
        .unwrap();
    let start = by_nick[1].nick.clone();
    let mut nicks: Vec<String> = Vec::new();
    Subscriber::query()
        .in_batches(1)
        .start(start)
        .each(&tx, async |batch| {
            // `subscribers.concat(relation)` loads the batch's relation.
            let rows = batch.relation().order_by(Subscriber::nick).all(&tx).await?;
            nicks.extend(rows.into_iter().map(|r| r.nick));
            Ok(())
        })
        .await
        .unwrap();
    check("L772", &nicks);
}

#[tokio::test]
async fn batches__test_in_batches_should_use_any_column_as_primary_key_when_start_is_not_specified()
{
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (walked, sql) = capture(
        Subscriber::query()
            .in_batches(1)
            .load(true)
            .each(&tx, async |_| Ok(())),
    )
    .await;
    walked.unwrap();
    check("L776", &sent(&sql));
}

/// `Post.limit(limit).in_batches(of: size, load: load) { |batch| total += batch.count }`.
async fn limited_total(
    tx: &Transaction<'_>,
    limit: u64,
    size: u64,
    load: bool,
    ranges: Option<bool>,
) -> u64 {
    let mut batches = Post::query().limit(limit).in_batches(size).load(load);
    if let Some(r) = ranges {
        batches = batches.use_ranges(r);
    }
    let mut seen = 0_u64;
    batches
        .each(tx, async |batch| {
            seen += batch.len();
            Ok(())
        })
        .await
        .unwrap();
    seen
}

#[tokio::test]
async fn batches__test_in_batches_should_return_limit_records_when_limit_is_less_than_batch_size_and_load_is_load(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    for load in [true, false] {
        check("L920#0", &limited_total(&tx, 3, 5, load, None).await);
    }
}

#[tokio::test]
async fn batches__test_in_batches_should_return_limit_records_when_limit_is_greater_than_batch_size_and_load_is_load(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    for load in [true, false] {
        check("L932#0", &limited_total(&tx, 5, 3, load, None).await);
    }
}

#[tokio::test]
async fn batches__test_in_batches_should_return_limit_records_when_limit_is_greater_than_batch_size_with_use_ranges_and_load_is_load(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    for load in [true, false] {
        check("L944#0", &limited_total(&tx, 5, 3, load, Some(true)).await);
    }
}

#[tokio::test]
async fn batches__test_in_batches_should_return_limit_records_when_limit_is_a_multiple_of_the_batch_size_and_load_is_load(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    for load in [true, false] {
        check("L956#0", &limited_total(&tx, 6, 3, load, None).await);
    }
}

#[tokio::test]
async fn batches__test_in_batches_should_return_no_records_if_the_limit_is_0_and_load_is_load() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    for load in [true, false] {
        check("L968#0", &limited_total(&tx, 0, 1, load, None).await);
    }
}

#[tokio::test]
async fn batches__test_in_batches_should_return_all_if_the_limit_is_greater_than_the_number_of_records_when_load_is_load(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let all = total(&tx).await;
    for load in [true, false] {
        check("L980#0", &limited_total(&tx, all + 1, 1, load, None).await);
    }
}

#[tokio::test]
async fn batches__test_find_each_iterates_over_composite_primary_key() {
    // `Cpk::Order`: a composite primary key.
    if gap("persistence-composite-key") {
        return;
    }
    unreachable!("known gap: persistence-composite-key");
}

#[tokio::test]
async fn batches__test_in_batches_with_scope_and_using_composite_primary_key() {
    // `Cpk::Order`: a composite primary key.
    if gap("persistence-composite-key") {
        return;
    }
    unreachable!("known gap: persistence-composite-key");
}
