//! `batches_test.rb`, unit G2 (D188): the `find_each` / `find_in_batches` rows, the
//! `any column as primary key` rows, the `limit` rows and the zero-batch rows.
//!
//! Rails' `find_in_batches(start:, finish:)` is `in_batches(load: true)` yielding `to_a`, so
//! the rows that pass a bound walk `in_batches(..).load(true)`. The composite-key rows are
//! gapped (`composite-key-batch-order`).

use loco_orm::raw::condition;
use loco_orm::BatchOrder;
use loco_orm_conformance::ar::assoc::ck::CkOrder;
use loco_orm_conformance::ar::assoc::g2::PostSlice;
use loco_orm_conformance::ar::assoc::l1::StampedDeveloper;
use loco_orm_conformance::ar::assoc::q6::Subscriber;
use loco_orm_conformance::models::Post;
use loco_orm_conformance::oracle::unchecked;
use loco_orm_conformance::prelude::*;

/// `fixtures :posts, :subscribers, :developers, :cpk_orders`; the composite-key orders are not
/// modelled.
const FIXTURES: &[&str] = &["posts", "subscribers", "developers"];

/// Statements the walk sent inside the capture window.
const fn sent(sql: &Sql) -> usize {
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

/// `assert_kind_of Array, batch; assert_kind_of Post, batch.first` in the `nth` block: the type says the rest, the
/// first row has to be there.
fn check_first<T>(key: &str, nth: &mut usize, first: Option<&T>) {
    check(&format!("{key}/{}:assert", 2 * *nth + 1), &first.is_some());
    *nth += 1;
}

/// `@total = Post.count`, taken outside the counted window.
async fn total(tx: &Transaction<'_>) -> u64 {
    u64::try_from(Post::query().count().on(tx).await.unwrap()).unwrap()
}

#[tokio::test]
async fn batches__test_each_should_execute_one_query_per_batch() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (walked, sql) = Box::pin(capture(
        Post::query()
            .batch_size(1)
            .find_each(async |_| Ok(()))
            .on(&tx),
    ))
    .await;
    walked.unwrap();
    check("L19", &sent(&sql));
}

#[tokio::test]
async fn batches__test_each_should_not_return_query_chain_and_execute_only_one_query() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (walked, sql) = Box::pin(capture(
        Post::query()
            .batch_size(100_000)
            .find_each(async |_| Ok(()))
            .on(&tx),
    ))
    .await;
    walked.unwrap();
    check("L27", &sent(&sql));
    unchecked(
        "L27/0:assert_nil",
        &["assert_nil"],
        "`find_each` answers the number of rows it handed over, by its type never a query",
    );
}

#[tokio::test]
async fn batches__test_each_should_execute_if_id_is_in_select() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `select("id, title, type")`: a walk reads whole records, and the record of three columns is the model that has
    // those three (D6207). No select list is on the query.
    let (walked, sql) = Box::pin(capture(
        PostSlice::query()
            .batch_size(2)
            .find_each(async |_| Ok(()))
            .on(&tx),
    ))
    .await;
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
        .find_each(|_| {
            seen += 1;
            async { Ok(()) }
        })
        .on(&tx)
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
        .find_each(|post| {
            rows.push(post);
            async { Ok(()) }
        })
        .on(&tx)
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
        .order(Post::legacy_comments_count.desc())
        .find_each(async |_| Ok(()))
        .on(&tx)
        .await;
    check("L109", &walked.as_ref().err().map(ToString::to_string));
}

#[tokio::test]
async fn batches__test_find_in_batches_should_return_batches() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let mut nth = 0;
    let (walked, sql) = Box::pin(capture(
        Post::query()
            .batch_size(1)
            .find_in_batches(|batch| {
                check_first("L117", &mut nth, batch.first());
                async { Ok(()) }
            })
            .on(&tx),
    ))
    .await;
    walked.unwrap();
    check("L117", &sent(&sql));
}

#[tokio::test]
async fn batches__test_find_in_batches_should_end_at_the_finish_option() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let mut nth = 0;
    let (walked, sql) = capture(
        Post::query()
            .batch_size(1)
            .in_batches()
            .load(true)
            .finish(5)
            .each(|batch| {
                check_first("L135", &mut nth, batch.rows().unwrap_or_default().first());
                async { Ok(()) }
            })
            .on(&tx),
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
    let (walked, sql) = Box::pin(capture(
        Post::query()
            .batch_size(all)
            .find_in_batches(async |_| Ok(()))
            .on(&tx),
    ))
    .await;
    walked.unwrap();
    check("L144", &sent(&sql));
    let (walked, sql) = Box::pin(capture(
        Post::query()
            .batch_size(all + 1)
            .find_in_batches(async |_| Ok(()))
            .on(&tx),
    ))
    .await;
    walked.unwrap();
    check("L148", &sent(&sql));
}

#[tokio::test]
async fn batches__test_find_in_batches_should_quote_batch_order() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let mut nth = 0;
    let (walked, sql) = Box::pin(capture(
        Post::query()
            .batch_size(1)
            .find_in_batches(|batch| {
                check_first("L154", &mut nth, batch.first());
                async { Ok(()) }
            })
            .on(&tx),
    ))
    .await;
    walked.unwrap();
    check("L154", &ordered_by_id(&sql, ""));
}

#[tokio::test]
async fn batches__test_find_in_batches_should_use_any_column_as_primary_key() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let by_nick = Subscriber::query()
        .order(Subscriber::nick)
        .all()
        .on(&tx)
        .await
        .unwrap();
    let start = by_nick[1].nick.clone();
    // `find_in_batches` is `in_batches(load: true)` yielding each batch's rows.
    let mut nicks: Vec<String> = Vec::new();
    Subscriber::query()
        .batch_size(1)
        .in_batches()
        .load(true)
        .start(start)
        .each(|batch| {
            for row in batch.rows().unwrap_or_default() {
                nicks.push(row.nick.clone());
            }
            async { Ok(()) }
        })
        .on(&tx)
        .await
        .unwrap();
    let expected: Vec<_> = by_nick[1..].iter().map(|s| s.nick.clone()).collect();
    check("L266#0", &expected);
    check("L266#0", &nicks);
}

#[tokio::test]
async fn batches__test_find_in_batches_should_use_any_column_as_primary_key_when_start_is_not_specified(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let mut nth = 0;
    let (walked, sql) = Box::pin(capture(
        Subscriber::query()
            .batch_size(1)
            .find_in_batches(|batch| {
                check_first("L270", &mut nth, batch.first());
                async { Ok(()) }
            })
            .on(&tx),
    ))
    .await;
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
        .find_in_batches(|batch| {
            seen += batch.len() as u64;
            async { Ok(()) }
        })
        .on(&tx)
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
        .find_in_batches(|batch| {
            batches.push(batch);
            async { Ok(()) }
        })
        .on(&tx)
        .await
        .unwrap();
    let seen: u64 = batches.iter().map(|b| b.len() as u64).sum();
    check("L310", &seen);
}

#[tokio::test]
async fn batches__test_in_batches_touch_all_returns_zero_when_no_batches() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let n = StampedDeveloper::filter(condition("1=0"))
        .batch_size(2)
        .in_batches()
        .touch_all(None)
        .on(&tx)
        .await;
    check("L408", &n);
}

#[tokio::test]
async fn batches__test_in_batches_delete_all_returns_zero_when_no_batches() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let n = Post::filter(condition("1=0"))
        .batch_size(2)
        .in_batches()
        .delete_all()
        .on(&tx)
        .await;
    check("L423", &n);
}

#[tokio::test]
async fn batches__test_in_batches_when_loaded_runs_no_queries_when_batching_over_cpk_model() {
    let cx = Cx::new(&["cpk_orders"]).await;
    let tx = cx.tx().await;
    // `order(shop_id: :asc, id: :desc)`, loaded; the walk re-sorts it as `order: [:desc, :asc]`.
    let loaded = CkOrder::query()
        .order(CkOrder::shop_id)
        .order(CkOrder::id.desc())
        .load()
        .on(&tx)
        .await
        .unwrap();
    let sorted = CkOrder::query()
        .order(CkOrder::shop_id.desc())
        .order(CkOrder::id)
        .all()
        .on(&tx)
        .await
        .unwrap();
    let expected = &sorted[1..sorted.len() - 1];
    let start = (expected[0].shop_id, expected[0].id);
    let last = &expected[expected.len() - 1];
    let finish = (last.shop_id, last.id);
    // `Loaded::in_batches` takes no executor: a loaded relation cannot send a statement.
    let (batches, sql) = capture(async {
        loaded
            .in_batches(1)
            .map(|walk| {
                walk.start(start)
                    .finish(finish)
                    .orders([BatchOrder::Desc, BatchOrder::Asc])
                    .all()
            })
            .unwrap_or_default()
    })
    .await;
    check("L559", &sent(&sql));
    let walked: Vec<AsCpk<'_>> = batches.iter().flatten().map(AsCpk).collect();
    check("L565", &walked);
}

#[tokio::test]
async fn batches__test_in_batches_should_use_any_column_as_primary_key() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let by_nick = Subscriber::query()
        .order(Subscriber::nick)
        .all()
        .on(&tx)
        .await
        .unwrap();
    let start = by_nick[1].nick.clone();
    let nicks = std::cell::RefCell::new(Vec::<String>::new());
    Subscriber::query()
        .batch_size(1)
        .in_batches()
        .start(start)
        .each(async |batch| {
            // `subscribers.concat(relation)` loads the batch's relation.
            let rows = batch.relation().all().on(&tx).await?;
            nicks.borrow_mut().extend(rows.into_iter().map(|r| r.nick));
            Ok(())
        })
        .on(&tx)
        .await
        .unwrap();
    let expected: Vec<_> = by_nick[1..].iter().map(|s| s.nick.clone()).collect();
    check("L772#0", &expected);
    check("L772#0", &nicks.into_inner());
}

#[tokio::test]
async fn batches__test_in_batches_should_use_any_column_as_primary_key_when_start_is_not_specified()
{
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let mut nth = 0;
    let (walked, sql) = capture(
        Subscriber::query()
            .batch_size(1)
            .in_batches()
            .load(true)
            .each(|batch| {
                check_first("L776", &mut nth, batch.rows().unwrap_or_default().first());
                async { Ok(()) }
            })
            .on(&tx),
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
) -> i64 {
    let mut batches = Post::query()
        .limit(limit)
        .batch_size(size)
        .in_batches()
        .load(load);
    if let Some(r) = ranges {
        batches = batches.use_ranges(r);
    }
    let seen = std::cell::Cell::new(0);
    batches
        .each(async |batch| {
            seen.set(seen.get() + batch.relation().count().on(tx).await?);
            Ok(())
        })
        .on(tx)
        .await
        .unwrap();
    seen.get()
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

/// A `Cpk::Order` as Rails records it (the class name is Rails' own).
struct AsCpk<'a>(&'a CkOrder);

impl Ser for AsCpk<'_> {
    fn ser(&self) -> serde_json::Value {
        let mut v = loco_orm_conformance::ser::record(self.0);
        v["__record"] = serde_json::json!("Cpk::Order");
        v
    }
}

/// `Cpk::Order.order(*Cpk::Order.primary_key)`.
fn by_key() -> Query<CkOrder> {
    CkOrder::query().order(CkOrder::shop_id).order(CkOrder::id)
}

#[tokio::test]
async fn batches__test_find_each_iterates_over_composite_primary_key() {
    let cx = Cx::new(&["cpk_orders"]).await;
    let tx = cx.tx().await;
    let orders = by_key().all().on(&tx).await.unwrap();
    let mut seen: Vec<CkOrder> = Vec::new();
    CkOrder::query()
        .batch_size(1)
        .find_each(|order| {
            seen.push(order);
            async { Ok(()) }
        })
        .on(&tx)
        .await
        .unwrap();
    for (i, order) in seen.iter().enumerate() {
        check(&format!("L1058#{i}"), &AsCpk(&orders[i]));
        check(&format!("L1058#{i}"), &AsCpk(order));
    }
    check("L1061#0", &orders.len());
    check("L1061#0", &seen.len());
}

#[tokio::test]
async fn batches__test_in_batches_with_scope_and_using_composite_primary_key() {
    let cx = Cx::new(&["cpk_orders"]).await;
    let tx = cx.tx().await;
    let firsts = by_key().limit(2).all().on(&tx).await.unwrap();
    let first = &firsts[0];
    // `where("shop_id > ? OR shop_id = ? AND id > ?", shop_id, shop_id, id)`
    let after = CkOrder::filter(Cond::any_of([
        CkOrder::shop_id.gt(first.shop_id),
        Cond::all_of([CkOrder::shop_id.eq(first.shop_id), CkOrder::id.gt(first.id)]),
    ]));
    let batch = after
        .batch_size(1)
        .in_batches()
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let relation = batch.relation().first().on(&tx).await.unwrap().unwrap();
    check("L1080#0", &AsCpk(&firsts[1]));
    check("L1080#0", &AsCpk(&relation));
}

// ---- default scopes and batches (unit DS, D217) ----------------------------------------------

#[tokio::test]
async fn batches__test_find_in_batches_should_ignore_the_order_default_scope() {
    use loco_orm_conformance::ar::eg::EgDefaultPost;
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `PostWithDefaultScope` orders by title; the walk is in key order (`find_in_batches`
    // ignores the order of the relation, default scope included).
    let mut posts: Vec<EgDefaultPost> = Vec::new();
    EgDefaultPost::query()
        .find_in_batches(|batch| {
            posts.extend(batch);
            async { Ok(()) }
        })
        .on(&tx)
        .await
        .unwrap();
    check("L208", &posts.first());
    check("L209", &posts.first().map(|p| p.id.into_inner()));
}

#[tokio::test]
async fn batches__test_find_in_batches_should_not_ignore_the_default_scope_if_it_is_other_then_order(
) {
    use loco_orm_conformance::ar::sc::SpecialPostWithDefaultScope;
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let mut posts: Vec<SpecialPostWithDefaultScope> = Vec::new();
    SpecialPostWithDefaultScope::query()
        .find_in_batches(|batch| {
            posts.extend(batch);
            async { Ok(()) }
        })
        .on(&tx)
        .await
        .unwrap();
    let mut ids: Vec<i64> = posts.iter().map(|p| p.id.into_inner()).collect();
    ids.sort_unstable();
    check("L254", &ids);
}
