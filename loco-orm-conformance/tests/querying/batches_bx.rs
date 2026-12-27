//! `batches_test.rb`, unit BX (D236): the `start:` / `order:` / `error_on_ignore:` rows and the
//! composite-key walks with a direction per key column (`order: [:asc, :desc]`).
//!
//! Rails' `find_in_batches` is `in_batches(load: true)` handing over the rows, so the rows
//! that pass a bound or an order walk `in_batches(..).load(true)`. Custom `cursor:` columns
//! and the `ActiveRecord.error_on_ignored_order` switch are gapped (`batches-cursor-columns`,
//! `batches-error-on-ignored-order`).

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use loco_orm::BatchOrder;
use loco_orm_conformance::ar::assoc::ck::CkOrder;
use loco_orm_conformance::ar::assoc::l1::PostWithDefaultScope;
use loco_orm_conformance::models::{CpkBook, Post};
use loco_orm_conformance::oracle::Dialect as OracleDialect;
use loco_orm_conformance::prelude::*;

const FIXTURES: &[&str] = &["posts", "subscribers", "developers"];

const fn sent(sql: &Sql) -> usize {
    sql.statements.len()
}

/// `assert_raise(.., match: text)`: where `text` is in the message, without the label our `Display` leads with.
fn matched_at<T>(result: &Result<T>, text: &str) -> Option<usize> {
    let error = result.as_ref().err()?;
    let message = error.to_string();
    let bare = message
        .strip_prefix(&format!("{}: ", error.label()))
        .unwrap_or(&message);
    bare.find(text)
}

/// `assert_nothing_raised`: Rails records `nil`; an `Err` is its message.
fn raised<T>(r: &Result<T>) -> Option<String> {
    r.as_ref().err().map(ToString::to_string)
}

/// `assert_kind_of Array, batch; assert_kind_of Post, batch.first` in the `nth` block: the type says the rest, the
/// first row has to be there.
fn check_first<T>(key: &str, nth: &mut usize, first: Option<&T>) {
    check(&format!("{key}/{}:assert", 2 * *nth + 1), &first.is_some());
    *nth += 1;
}

/// `assert_queries_match(/ORDER BY "posts"."id" DESC/)`: `None` when a statement matches.
fn ordered_by_id_desc(sql: &Sql) -> Option<String> {
    let found = sql
        .statements
        .iter()
        .any(|s| s.to_lowercase().contains(r#"order by "posts"."id" desc"#));
    (!found).then(|| "no statement matched".to_owned())
}

/// Counts the `warn` events a walk logs (Rails' `assert_called(logger, :warn)`).
struct Warnings(Arc<AtomicU64>);

impl tracing::Subscriber for Warnings {
    fn enabled(&self, _: &tracing::Metadata<'_>) -> bool {
        true
    }
    fn new_span(&self, _: &tracing::span::Attributes<'_>) -> tracing::span::Id {
        tracing::span::Id::from_u64(1)
    }
    fn record(&self, _: &tracing::span::Id, _: &tracing::span::Record<'_>) {}
    fn record_follows_from(&self, _: &tracing::span::Id, _: &tracing::span::Id) {}
    fn event(&self, event: &tracing::Event<'_>) {
        if *event.metadata().level() == tracing::Level::WARN {
            self.0.fetch_add(1, Ordering::SeqCst);
        }
    }
    fn enter(&self, _: &tracing::span::Id) {}
    fn exit(&self, _: &tracing::span::Id) {}
}

#[tokio::test]
async fn batches__test_warn_if_order_scope_is_set() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let warnings = Arc::new(AtomicU64::new(0));
    let guard = tracing::subscriber::set_default(Warnings(warnings.clone()));
    Post::query()
        .order(Post::title)
        .find_each(async |_| Ok(()))
        .on(&tx)
        .await
        .unwrap();
    drop(guard);
    check("L99", &warnings.load(Ordering::SeqCst));
}

#[tokio::test]
async fn batches__test_find_in_batches_should_start_from_the_start_option() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let mut nth = 0;
    let (walked, sql) = capture(
        Post::query()
            .batch_size(1)
            .in_batches()
            .load(true)
            .start(2)
            .each(|batch| {
                check_first("L126", &mut nth, batch.rows().unwrap_or_default().first());
                async { Ok(()) }
            })
            .on(&tx),
    )
    .await;
    walked.unwrap();
    check("L126", &sent(&sql));
}

#[tokio::test]
async fn batches__test_find_in_batches_should_quote_batch_order_with_desc_order() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let mut nth = 0;
    let (walked, sql) = capture(
        Post::query()
            .batch_size(1)
            .in_batches()
            .load(true)
            .order(BatchOrder::Desc)
            .each(|batch| {
                check_first("L163", &mut nth, batch.rows().unwrap_or_default().first());
                async { Ok(()) }
            })
            .on(&tx),
    )
    .await;
    walked.unwrap();
    check("L163", &ordered_by_id_desc(&sql));
}

#[tokio::test]
async fn batches__test_find_in_batches_should_error_on_ignore_the_order() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let walked = PostWithDefaultScope::query()
        .in_batches()
        .load(true)
        .error_on_ignore(true)
        .each(async |_| Ok(()))
        .on(&tx)
        .await;
    check_err("L213", &walked);
}

/// `ActiveRecord.error_on_ignored_order = true`, set on the pool for one walk.
#[tokio::test]
async fn batches__test_find_in_batches_should_not_error_if_config_overridden() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    cx.db().set_error_on_ignored_order(true);
    let walked = PostWithDefaultScope::query()
        .in_batches()
        .load(true)
        .error_on_ignore(false)
        .each(async |_| Ok(()))
        .on(&tx)
        .await;
    cx.db().set_error_on_ignored_order(false);
    check("L222", &raised(&walked));
}

#[tokio::test]
async fn batches__test_find_in_batches_should_error_on_config_specified_to_error() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    cx.db().set_error_on_ignored_order(true);
    let walked = PostWithDefaultScope::query()
        .find_in_batches(async |_| Ok(()))
        .on(&tx)
        .await;
    cx.db().set_error_on_ignored_order(false);
    check_err("L234", &walked);
}

#[tokio::test]
async fn batches__test_find_in_batches_should_not_error_by_default() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let walked = PostWithDefaultScope::query()
        .find_in_batches(async |_| Ok(()))
        .on(&tx)
        .await;
    check("L243", &raised(&walked));
}

/// `Post.in_batches(cursor: :title) { }`.
async fn by_title(tx: &Transaction<'_>) -> Result<u64> {
    Post::query()
        .in_batches()
        .cursor(Post::title)
        .each(async |_| Ok(()))
        .on(tx)
        .await
}

/// `Post.in_batches(cursor: :title)` over the table's indexes: a column that is not unique (or
/// is unique only in part) is refused; the primary key and a full unique index are accepted.
#[tokio::test]
async fn batches__test_in_batches_with_custom_columns_raises_when_non_unique_columns() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let db = cx.db();
    db.clear_schema_cache();
    // Non unique column.
    let refused = by_title(&tx).await;
    check_err("L845", &refused);
    check(
        "L845/2:assert",
        &matched_at(&refused, "must include a primary key"),
    );
    // Primary key column.
    let by_id = Post::query()
        .in_batches()
        .cursor(Post::id)
        .each(async |_| Ok(()))
        .on(&tx)
        .await;
    check("L850", &raised(&by_id));
    loco_orm::raw::execute("CREATE INDEX index_posts_on_title ON posts (title)")
        .run()
        .on(&tx)
        .await
        .unwrap();
    db.clear_schema_cache();
    // Non unique indexed column.
    let refused = by_title(&tx).await;
    check_err("L859", &refused);
    check(
        "L859/2:assert",
        &matched_at(&refused, "must include a primary key"),
    );
    loco_orm::raw::execute("DROP INDEX index_posts_on_title")
        .run()
        .on(&tx)
        .await
        .unwrap();
    if OracleDialect::current() == OracleDialect::Postgres {
        loco_orm::raw::execute(
            "CREATE UNIQUE INDEX index_posts_on_title ON posts (title) WHERE id > 5",
        )
        .run()
        .on(&tx)
        .await
        .unwrap();
        db.clear_schema_cache();
        // Column having a unique, but partial, index.
        let refused = by_title(&tx).await;
        check_err("L870", &refused);
        check(
            "L870/2:assert",
            &matched_at(&refused, "must include a primary key"),
        );
        loco_orm::raw::execute("DROP INDEX index_posts_on_title")
            .run()
            .on(&tx)
            .await
            .unwrap();
    }
    loco_orm::raw::execute("CREATE UNIQUE INDEX index_posts_on_title ON posts (title)")
        .run()
        .on(&tx)
        .await
        .unwrap();
    db.clear_schema_cache();
    check("L879", &raised(&by_title(&tx).await));
}

// ---- composite keys ---------------------------------------------------------------------------

/// A `Cpk::Order` as Rails records it.
struct AsOrder<'a>(&'a CkOrder);

impl Ser for AsOrder<'_> {
    fn ser(&self) -> serde_json::Value {
        let mut v = loco_orm_conformance::ser::record(self.0);
        v["__record"] = serde_json::json!("Cpk::Order");
        v
    }
}

/// A `Cpk::Book` as Rails records it.
struct AsBook<'a>(&'a CpkBook);

impl Ser for AsBook<'_> {
    fn ser(&self) -> serde_json::Value {
        let mut v = loco_orm_conformance::ser::record(self.0);
        v["__record"] = serde_json::json!("Cpk::Book");
        v
    }
}

/// `Cpk::Order.order(*Cpk::Order.primary_key)`.
fn orders_by_key() -> Query<CkOrder> {
    CkOrder::query().order(CkOrder::shop_id).order(CkOrder::id)
}

/// `Cpk::Book.order(author_id: :asc, id: :desc)`.
fn books_by_key() -> Query<CpkBook> {
    CpkBook::query()
        .order(CpkBook::author_id)
        .order(CpkBook::id.desc())
}

/// The three books of `Cpk::Book.insert_all!([{ author_id: 1, id: 1 }, ..])`.
async fn insert_books(tx: &Transaction<'_>, rows: [(i32, i32); 3]) {
    CpkBook::insert_all(rows.map(|(author_id, id)| {
        CpkBook::new()
            .set(CpkBook::author_id, author_id)
            .set(CpkBook::id, id)
    }))
    .run()
    .on(tx)
    .await
    .unwrap();
}

const DIRECTIONS: [BatchOrder; 2] = [BatchOrder::Asc, BatchOrder::Desc];

#[tokio::test]
async fn batches__test_in_batches_should_start_from_the_start_option_when_using_composite_primary_key(
) {
    let cx = Cx::new(&["cpk_orders"]).await;
    let tx = cx.tx().await;
    let order = orders_by_key().all().on(&tx).await.unwrap().swap_remove(1);
    let batch = CkOrder::query()
        .batch_size(1)
        .in_batches()
        .start((order.shop_id, order.id))
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let first = batch.relation().first().on(&tx).await.unwrap().unwrap();
    check("L1067#0", &AsOrder(&order));
    check("L1067#0", &AsOrder(&first));
}

#[tokio::test]
async fn batches__test_in_batches_should_end_at_the_finish_option_when_using_composite_primary_key()
{
    let cx = Cx::new(&["cpk_orders"]).await;
    let tx = cx.tx().await;
    let all = orders_by_key().all().on(&tx).await.unwrap();
    let order = &all[all.len() - 2];
    let batches = CkOrder::query()
        .batch_size(1)
        .in_batches()
        .finish((order.shop_id, order.id))
        .all()
        .on(&tx)
        .await
        .unwrap();
    let last = batches
        .last()
        .unwrap()
        .relation()
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L1073#0", &AsOrder(order));
    check("L1073#0", &AsOrder(last.last().unwrap()));
}

#[tokio::test]
async fn batches__test_find_each_with_multiple_column_ordering_and_using_composite_primary_key() {
    let cx = Cx::new(&["posts"]).await;
    let tx = cx.tx().await;
    insert_books(&tx, [(1, 1), (2, 1), (2, 2)]).await;
    let books = books_by_key().all().on(&tx).await.unwrap();
    let mut seen: Vec<CpkBook> = Vec::new();
    CpkBook::query()
        .batch_size(1)
        .in_batches()
        .orders(DIRECTIONS)
        .each_record(|book| {
            seen.push(book);
            async { Ok(()) }
        })
        .on(&tx)
        .await
        .unwrap();
    for (i, book) in seen.iter().enumerate() {
        check(&format!("L1093#{i}"), &AsBook(&books[i]));
        check(&format!("L1093#{i}"), &AsBook(book));
    }
    check("L1096#0", &books.len());
    check("L1096#0", &seen.len());
}

#[tokio::test]
async fn batches__test_in_batches_should_start_from_the_start_option_when_using_composite_primary_key_with_multiple_column_ordering(
) {
    let cx = Cx::new(&["posts"]).await;
    let tx = cx.tx().await;
    insert_books(&tx, [(1, 1), (1, 2), (1, 3)]).await;
    let second = books_by_key().all().on(&tx).await.unwrap().swap_remove(1);
    let batch = CpkBook::query()
        .batch_size(1)
        .in_batches()
        .start((second.author_id, second.id))
        .orders(DIRECTIONS)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let first = batch.relation().first().on(&tx).await.unwrap().unwrap();
    check("L1107#0", &AsBook(&second));
    check("L1107#0", &AsBook(&first));
}

#[tokio::test]
async fn batches__test_in_batches_should_end_at_the_finish_option_when_using_composite_primary_key_with_multiple_column_ordering(
) {
    let cx = Cx::new(&["posts"]).await;
    let tx = cx.tx().await;
    insert_books(&tx, [(1, 1), (1, 2), (1, 3)]).await;
    let second = books_by_key().all().on(&tx).await.unwrap().swap_remove(1);
    let batches = CpkBook::query()
        .batch_size(1)
        .in_batches()
        .finish((second.author_id, second.id))
        .orders(DIRECTIONS)
        .all()
        .on(&tx)
        .await
        .unwrap();
    let first = batches
        .last()
        .unwrap()
        .relation()
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L1118#0", &AsBook(&second));
    check("L1118#0", &AsBook(&first));
}

#[tokio::test]
async fn batches__test_in_batches_with_scope_and_multiple_column_ordering_and_using_composite_primary_key(
) {
    let cx = Cx::new(&["posts"]).await;
    let tx = cx.tx().await;
    insert_books(&tx, [(1, 1), (1, 2), (1, 3)]).await;
    let firsts = books_by_key().limit(2).all().on(&tx).await.unwrap();
    let book1 = &firsts[0];
    // `where("author_id >= ? AND id < ?", author_id, id)`
    let scope = CpkBook::filter(Cond::all_of([
        CpkBook::author_id.ge(book1.author_id),
        CpkBook::id.lt(book1.id),
    ]));
    let batch = scope
        .batch_size(1)
        .in_batches()
        .orders(DIRECTIONS)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let first = batch.relation().first().on(&tx).await.unwrap().unwrap();
    check("L1130#0", &AsBook(&firsts[1]));
    check("L1130#0", &AsBook(&first));
}
