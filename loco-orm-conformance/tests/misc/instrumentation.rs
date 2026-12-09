//! `instrumentation_test.rb`, `structured_event_subscriber_test.rb`, `log_subscriber_test.rb` (D255).
//!
//! `ActiveSupport::Notifications` `sql.active_record` is `Db::on_statement` (SPEC §7.8): a hook
//! on the pool records what each statement reported. Rails' `payload[:name]` is the model name
//! and a verb (`Book Load`); loco-orm reports the typed half, `Operation`, so the name is built
//! from `Model::NAME` and the operation's verb. The verbs that the operation cannot tell apart
//! (`Pluck`, `Count`, `Update All`, `Delete All`, `Eager Load`, `Exists?`) are the
//! `statement-name` gap, and the rows that need them are known gaps.
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use loco_orm::{Db, Model, Operation};
use loco_orm_conformance::ar::as_::Author as AsAuthor;
use loco_orm_conformance::ar::assoc::h1::Developer as DevH1;
use loco_orm_conformance::ar::assoc::hb::{HbLesson, HbStudent};
use loco_orm_conformance::models::Book;
use loco_orm_conformance::oracle::{known_gap, Dialect as OracleDialect};
use loco_orm_conformance::prelude::*;

fn gap(slug: &str) -> bool {
    known_gap(OracleDialect::Sqlite, slug) || known_gap(OracleDialect::Postgres, slug)
}

/// What one `sql.active_record` notification carried.
#[derive(Clone, Debug)]
struct Seen {
    operation: Operation,
    sql: String,
    returned: Option<u64>,
    affected: Option<u64>,
    asynchronous: bool,
    elapsed: Duration,
    binds: Vec<loco_orm::types::Value>,
}

type Log = Arc<Mutex<Vec<Seen>>>;

/// `ActiveSupport::Notifications.subscribe("sql.active_record")`: every statement from now on.
fn subscribe(db: &Db) -> Log {
    let seen: Log = Arc::default();
    let sink = Arc::clone(&seen);
    db.on_statement(move |event| {
        sink.lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(Seen {
                operation: event.operation(),
                sql: event.sql().to_owned(),
                returned: event.rows_returned(),
                affected: event.rows_affected(),
                asynchronous: event.is_async(),
                elapsed: event.elapsed(),
                binds: event.binds().to_vec(),
            });
    });
    seen
}

fn drain(log: &Log) -> Vec<Seen> {
    std::mem::take(&mut *log.lock().unwrap_or_else(PoisonError::into_inner))
}

/// `capture_notifications { .. }.find { _1.payload[:sql].match?(word) }`.
fn first_of(seen: &[Seen], operation: Operation) -> Option<&Seen> {
    seen.iter().find(|s| s.operation == operation)
}

/// `payload[:name]` as far as the typed operation tells it: `Book Load`, `Book Create`,
/// `Book Update`, `Book Destroy`.
fn payload_name<M: Model>(seen: &Seen) -> String {
    let verb = match seen.operation {
        Operation::Select => "Load",
        Operation::Insert => "Create",
        Operation::Update => "Update",
        Operation::Delete => "Destroy",
        Operation::Transaction => "TRANSACTION",
        Operation::Other => "SCHEMA",
    };
    format!("{} {verb}", M::NAME)
}

/// A row-level statement (not a transaction control or schema statement).
fn is_statement(op: &Operation) -> bool {
    match op {
        Operation::Insert => true,
        Operation::Update => true,
        Operation::Delete => true,
        Operation::Select => true,
        Operation::Transaction => false,
        Operation::Other => false,
    }
}

async fn make_book(db: &loco_orm::Transaction<'_>, name: &str) -> Book {
    Book::new()
        .name(name)
        .create(db)
        .await
        .unwrap_or_else(|e| panic!("instrumentation: {e}"))
}

#[tokio::test]
async fn instrumentation__test_payload_name_on_load() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    make_book(&tx, "test book").await;
    let log = subscribe(cx.db());
    Book::first(&tx)
        .await
        .unwrap_or_else(|e| panic!("instrumentation: {e}"));
    let seen = drain(&log);
    let name = first_of(&seen, Operation::Select).map(payload_name::<Book>);
    check("L22", &name);
}

#[tokio::test]
async fn instrumentation__test_payload_name_on_create() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let log = subscribe(cx.db());
    make_book(&tx, "test book").await;
    let seen = drain(&log);
    let name = first_of(&seen, Operation::Insert).map(payload_name::<Book>);
    check("L29", &name);
}

#[tokio::test]
async fn instrumentation__test_payload_name_on_update() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let book = Book::new()
        .name("test book")
        .format("paperback")
        .create(&tx)
        .await
        .unwrap_or_else(|e| panic!("instrumentation: {e}"));
    let log = subscribe(cx.db());
    book.change()
        .format("ebook")
        .update(&tx)
        .await
        .unwrap_or_else(|e| panic!("instrumentation: {e}"));
    let seen = drain(&log);
    let name = first_of(&seen, Operation::Update).map(payload_name::<Book>);
    check("L38", &name);
}

#[tokio::test]
async fn instrumentation__test_payload_name_on_update_all() {
    if gap("statement-name") {
        return;
    }
}

#[tokio::test]
async fn instrumentation__test_payload_name_on_eager_load() {
    if gap("statement-name") {
        return;
    }
}

#[tokio::test]
async fn instrumentation__test_payload_name_on_destroy() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let book = make_book(&tx, "test book").await;
    let log = subscribe(cx.db());
    book.delete(&tx)
        .await
        .unwrap_or_else(|e| panic!("instrumentation: {e}"));
    let seen = drain(&log);
    let name = first_of(&seen, Operation::Delete).map(payload_name::<Book>);
    check("L60", &name);
}

#[tokio::test]
async fn instrumentation__test_payload_name_on_delete_all() {
    if gap("statement-name") {
        return;
    }
}

#[tokio::test]
async fn instrumentation__test_payload_name_on_pluck() {
    if gap("statement-name") {
        return;
    }
}

#[tokio::test]
async fn instrumentation__test_payload_name_on_count() {
    if gap("statement-name") {
        return;
    }
}

#[tokio::test]
async fn instrumentation__test_payload_name_on_grouped_count() {
    if gap("statement-name") {
        return;
    }
}

#[tokio::test]
async fn instrumentation__test_payload_row_count_on_select_all() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    for _ in 0..10 {
        make_book(&tx, "row count book 1").await;
    }
    let log = subscribe(cx.db());
    Book::query()
        .filter(Book::name.eq("row count book 1"))
        .all(&tx)
        .await
        .unwrap_or_else(|e| panic!("instrumentation: {e}"));
    let seen = drain(&log);
    check(
        "L97",
        &first_of(&seen, Operation::Select).and_then(|s| s.returned),
    );
}

#[tokio::test]
async fn instrumentation__test_payload_row_count_on_pluck() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    for _ in 0..10 {
        make_book(&tx, "row count book 2").await;
    }
    let log = subscribe(cx.db());
    Book::query()
        .filter(Book::name.eq("row count book 2"))
        .select(Book::name)
        .all(&tx)
        .await
        .unwrap_or_else(|e| panic!("instrumentation: {e}"));
    let seen = drain(&log);
    check(
        "L106",
        &first_of(&seen, Operation::Select).and_then(|s| s.returned),
    );
}

#[tokio::test]
async fn instrumentation__test_payload_row_count_on_raw_sql() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    for _ in 0..10 {
        make_book(&tx, "row count book 3").await;
    }
    let log = subscribe(cx.db());
    loco_orm::raw::query::<(i64,)>("SELECT id FROM books WHERE name='row count book 3'")
        .all(&tx)
        .await
        .unwrap_or_else(|e| panic!("instrumentation: {e}"));
    let seen = drain(&log);
    check(
        "L116",
        &first_of(&seen, Operation::Select).and_then(|s| s.returned),
    );
}

#[tokio::test]
async fn instrumentation__test_payload_row_count_on_cache() {
    if gap("cached-statement-event") {
        return;
    }
}

#[tokio::test]
async fn instrumentation__test_payload_affected_rows() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let log = subscribe(cx.db());
    let rows = ["One", "Two", "Three", "Four"].map(|n| Book::new().name(n));
    Book::insert_many(rows)
        .run(&tx)
        .await
        .unwrap_or_else(|e| panic!("instrumentation: {e}"));
    Book::query()
        .filter(Book::name.in_list(["One", "Two", "Three"]))
        .select(Book::id)
        .all(&tx)
        .await
        .unwrap_or_else(|e| panic!("instrumentation: {e}"));
    Book::query()
        .filter(Book::name.in_list(["One", "Two", "Three"]))
        .change()
        .status(Some(2))
        .update_all(&tx)
        .await
        .unwrap_or_else(|e| panic!("instrumentation: {e}"));
    for _ in 0..2 {
        Book::query()
            .filter(Book::name.in_list(["Three", "Four"]))
            .delete_all(&tx)
            .await
            .unwrap_or_else(|e| panic!("instrumentation: {e}"));
    }
    let seen: Vec<Seen> = drain(&log)
        .into_iter()
        .filter(|s| s.operation != Operation::Transaction)
        .collect();
    let affected: Vec<Option<u64>> = seen.iter().map(|s| s.affected).collect();
    check("L179", &affected.first().copied().flatten());
    // L180 `refute_equal first, second` is not checked: the read's `affected_rows` is 0 on
    // SQLite and its row count on PostgreSQL in Rails; a loco-orm read reports `rows_returned`,
    // and `rows_affected` is `None`.
    check("L181", &affected.get(2).copied().flatten());
    check("L182", &affected.get(3).copied().flatten());
    check("L183", &affected.get(4).copied().flatten());
}

#[tokio::test]
async fn instrumentation__test_payload_affected_rows_cascade() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let log = subscribe(cx.db());
    let lesson = HbLesson::new()
        .name("Algebra")
        .create(&tx)
        .await
        .unwrap_or_else(|e| panic!("instrumentation: {e}"));
    lesson
        .assoc(HbLesson::students)
        .create(HbStudent::new().name("Jim"), &tx)
        .await
        .unwrap_or_else(|e| panic!("instrumentation: {e}"));
    HbStudent::query()
        .all_rows()
        .delete_all(&tx)
        .await
        .unwrap_or_else(|e| panic!("instrumentation: {e}"));
    let seen: Vec<Seen> = drain(&log)
        .into_iter()
        .filter(|s| is_statement(&s.operation))
        .collect();
    let counts: Vec<Option<u64>> = seen.iter().map(|s| s.affected.or(s.returned)).collect();
    check("L203", &counts.len());
    check("L204", &counts.get(3).copied().flatten());
}

#[tokio::test]
async fn instrumentation__test_no_instantiation_notification_when_no_records() {
    // `Db::on_instantiation` reports every result set, an empty one included (`Author`, `Book`
    // with `record_count() == 0`); Rails sends no `instantiation.active_record` for no records.
    if gap("instantiation-empty-set") {
        return;
    }
}

/// `subscribe("sql.active_record")` for the statements of `Book.count`: the `payload[:transaction]` of
/// each, as the id the transaction's `start_transaction` event carries.
fn count_transactions(db: &Db) -> Arc<Mutex<Vec<Option<u64>>>> {
    let seen: Arc<Mutex<Vec<Option<u64>>>> = Arc::default();
    let sink = Arc::clone(&seen);
    db.on_statement(move |event| {
        if event.operation() == Operation::Select && event.sql().contains("COUNT(*)") {
            sink.lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(event.transaction());
        }
    });
    seen
}

#[tokio::test]
async fn instrumentation__test_payload_without_an_open_transaction() {
    let cx = Cx::isolated(&[]).await;
    let counted = count_transactions(cx.db());
    Book::query()
        .count(cx.db())
        .await
        .unwrap_or_else(|e| panic!("instrumentation: {e}"));
    let counted = counted
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone();
    // `assert_nil event.payload.fetch(:transaction)` runs once, for "Book Count".
    for transaction in &counted {
        check("L223", transaction);
    }
    check("L230", &!counted.is_empty());
}

#[tokio::test]
async fn instrumentation__test_payload_with_an_open_transaction() {
    let cx = Cx::isolated(&[]).await;
    let counted = count_transactions(cx.db());
    let started: Arc<Mutex<Vec<u64>>> = Arc::default();
    let sink = Arc::clone(&started);
    cx.db().on_transaction(move |event| {
        if let loco_orm::TransactionEvent::Started { id, .. } = event {
            sink.lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(*id);
        }
    });
    cx.db()
        .transaction::<_, _, loco_orm::Error>(async |tx| Book::query().count(tx).await)
        .await
        .unwrap_or_else(|e| panic!("instrumentation: {e}"));
    let counted = counted
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone();
    let started = started
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone();
    // `assert_same expected_transaction, event.payload.fetch(:transaction)`: the statement
    // names the transaction that started for it.
    for transaction in &counted {
        check(
            "L241/0:assert",
            &(transaction.is_some() && started.first() == transaction.as_ref()),
        );
    }
    check("L251", &!counted.is_empty());
}

// ---- structured_event_subscriber_test.rb ------------------------------------------------------

#[tokio::test]
async fn structured_event_subscriber__test_schema_statements_are_ignored() {
    if gap("statement-name") {
        return;
    }
}

#[tokio::test]
async fn structured_event_subscriber__test_explain_statements_are_ignored() {
    if gap("statement-name") {
        return;
    }
}

/// `assert_event_reported("active_record.sql", payload: { sql: /SELECT .*?FROM .?developers.?/i })`:
/// a statement of the operation whose text matches the pattern, found in what was reported.
fn reported(seen: &[Seen], operation: Operation, table: &str) -> bool {
    seen.iter().any(|s| {
        s.operation == operation
            && s.sql.contains(&format!("FROM \"{table}\""))
            && s.sql.starts_with("SELECT")
    })
}

#[tokio::test]
async fn structured_event_subscriber__test_basic_query_logging() {
    let cx = Cx::new(&["developers"]).await;
    let tx = cx.tx().await;
    let log = subscribe(cx.db());
    let (_, sql) = capture(DevH1::query().all(&tx)).await;
    let seen = drain(&log);
    check("L56", &reported(&seen, Operation::Select, DevH1::TABLE));
    check_sql("L56", &sql);
    // `assert(event[:payload][:duration_ms] > 0)`.
    let select = first_of(&seen, Operation::Select);
    check("L63", &select.is_some_and(|s| s.elapsed > Duration::ZERO));
}

#[tokio::test]
async fn structured_event_subscriber__test_async_query() {
    let cx = Cx::new(&["developers"]).await;
    let tx = cx.tx().await;
    let log = subscribe(cx.db());
    // `subscriber.sql(Event.new(.., async: true))`: a statement a `load_async` handle ran.
    let mut loading = DevH1::query().load_async(&tx);
    loading
        .get()
        .await
        .unwrap_or_else(|e| panic!("instrumentation: {e}"));
    let seen = drain(&log);
    check(
        "L69",
        &seen
            .iter()
            .any(|s| s.operation == Operation::Select && s.asynchronous),
    );
}

#[tokio::test]
async fn structured_event_subscriber__test_exists_query_logging() {
    if gap("statement-name") {
        return;
    }
}

#[tokio::test]
async fn structured_event_subscriber__test_cached_queries() {
    if gap("cached-statement-event") {
        return;
    }
}

#[tokio::test]
async fn structured_event_subscriber__test_where_in_binds_logging_include_attribute_names() {
    let cx = Cx::new(&["developers"]).await;
    let tx = cx.tx().await;
    let log = subscribe(cx.db());
    let ids = [1_i64, 2, 3, 4, 5];
    let (_, sql) = capture(
        DevH1::query()
            .filter(DevH1::id.in_list(ids.map(Id::new)))
            .all(&tx),
    )
    .await;
    let seen = drain(&log);
    let binds: Vec<loco_orm::types::Value> = first_of(&seen, Operation::Select)
        .map(|s| s.binds.clone())
        .unwrap_or_default();
    let want: Vec<loco_orm::types::Value> = ids
        .iter()
        .map(|i| loco_orm::types::Value::I64(*i))
        .collect();
    check("L102", &(binds == want));
    check_sql("L102", &sql);
}

#[tokio::test]
async fn structured_event_subscriber__test_binary_data_is_not_logged() {
    if gap("log-subscriber") {
        return;
    }
}

#[tokio::test]
async fn structured_event_subscriber__test_binary_data_hash() {
    if gap("log-subscriber") {
        return;
    }
}

// ---- log_subscriber_test.rb ---------------------------------------------------------------------

#[tokio::test]
async fn log_subscriber__test_basic_query_logging() {
    if gap("log-subscriber") {
        return;
    }
}

#[tokio::test]
async fn log_subscriber__test_exists_query_logging() {
    if gap("log-subscriber") {
        return;
    }
}

#[tokio::test]
async fn log_subscriber__test_cached_queries() {
    if gap("log-subscriber") {
        return;
    }
}

#[tokio::test]
async fn log_subscriber__test_basic_query_doesnt_log_when_level_is_not_debug() {
    if gap("log-subscriber") {
        return;
    }
}

#[tokio::test]
async fn log_subscriber__test_cached_queries_doesnt_log_when_level_is_not_debug() {
    if gap("log-subscriber") {
        return;
    }
}

#[tokio::test]
async fn log_subscriber__test_where_in_binds_logging_include_attribute_names() {
    if gap("log-subscriber") {
        return;
    }
}

#[tokio::test]
async fn log_subscriber__test_binary_data_is_not_logged() {
    if gap("log-subscriber") {
        return;
    }
}

#[tokio::test]
async fn log_subscriber__test_binary_data_hash() {
    if gap("log-subscriber") {
        return;
    }
}
