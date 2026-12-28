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
use loco_orm_conformance::models::{Book, Topic};
use loco_orm_conformance::oracle::check_held;
use loco_orm_conformance::prelude::*;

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
    /// `payload[:name]` (`Book Load`, `SCHEMA`, ..); `None` when no model owns the statement.
    name: Option<String>,
    /// `payload[:cached]`.
    cached: bool,
    /// `payload[:connection]`: the pool the statement went to.
    pool: u64,
    /// The line the log subscriber writes for this statement; `None` when it ignores it.
    logged: Option<String>,
    /// `payload[:lock_wait]`: how long a deferred statement waited for a worker; `None` for another statement.
    lock_wait: Option<Duration>,
}

type Log = Arc<Mutex<Vec<Seen>>>;

/// `ActiveSupport::Notifications.subscribe("sql.active_record")`: every statement from now on.
fn subscribe(db: &Db) -> Log {
    let seen: Log = Arc::default();
    let sink = Arc::clone(&seen);
    db.on_statement_with_cached(move |event| {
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
                name: event.name(),
                cached: event.cached(),
                pool: event.connection_pool(),
                logged: event.log_line(),
                lock_wait: event.lock_wait(),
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

/// `payload[:name]`: the model and verb the statement reported (`Book Load`, `Book Create`).
fn payload_name<M: Model>(seen: &Seen) -> String {
    let _ = std::marker::PhantomData::<M>;
    seen.name.clone().unwrap_or_default()
}

/// The `(level, message)` lines a test logger collected.
pub type Lines = Arc<Mutex<Vec<(tracing::Level, String)>>>;

/// `ActiveRecord::Base.logger` at `level`: what `target` wrote (`loco_orm::sql` for the statements).
struct Logger {
    target: &'static str,
    level: tracing::Level,
    lines: Lines,
}

struct Message(String);

impl tracing::field::Visit for Message {
    fn record_debug(&mut self, field: &tracing::field::Field, value: &dyn std::fmt::Debug) {
        if field.name() == "message" {
            self.0 = format!("{value:?}");
        }
    }
}

impl tracing::Subscriber for Logger {
    fn register_callsite(
        &self,
        _: &'static tracing::Metadata<'static>,
    ) -> tracing::subscriber::Interest {
        tracing::subscriber::Interest::sometimes()
    }
    fn enabled(&self, metadata: &tracing::Metadata<'_>) -> bool {
        *metadata.level() <= self.level
    }
    fn new_span(&self, _: &tracing::span::Attributes<'_>) -> tracing::span::Id {
        tracing::span::Id::from_u64(1)
    }
    fn record(&self, _: &tracing::span::Id, _: &tracing::span::Record<'_>) {}
    fn record_follows_from(&self, _: &tracing::span::Id, _: &tracing::span::Id) {}
    fn event(&self, event: &tracing::Event<'_>) {
        if event.metadata().target() != self.target {
            return;
        }
        let mut message = Message(String::new());
        event.record(&mut message);
        self.lines
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push((*event.metadata().level(), message.0));
    }
    fn enter(&self, _: &tracing::span::Id) {}
    fn exit(&self, _: &tracing::span::Id) {}
}

/// `@logger = ActiveSupport::Logger.new; logger.level = level`, with the SQL log on `db`.
/// The guard keeps the logger installed for this test's thread; `logged(:debug)` is `debugs`.
fn install_logger(db: &Db, level: tracing::Level) -> (tracing::subscriber::DefaultGuard, Lines) {
    let installed = logged_to(loco_orm::exec::SQL_LOG_TARGET, level);
    db.log_statements();
    installed
}

/// A logger at `level` for this test's thread, and what `target` writes to it while the guard is held.
pub fn logged_to(
    target: &'static str,
    level: tracing::Level,
) -> (tracing::subscriber::DefaultGuard, Lines) {
    let lines: Lines = Arc::default();
    let guard = tracing::subscriber::set_default(Logger {
        target,
        level,
        lines: Arc::clone(&lines),
    });
    (guard, lines)
}

/// `@logger.logged(:debug)`.
fn debugs(lines: &Lines) -> Vec<String> {
    lines
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .iter()
        .filter(|(level, _)| *level == tracing::Level::DEBUG)
        .map(|(_, line)| line.clone())
        .collect()
}

/// A row-level statement (not a transaction control or schema statement).
const fn is_statement(op: Operation) -> bool {
    match op {
        Operation::Insert | Operation::Update | Operation::Delete | Operation::Select => true,
        Operation::Transaction | Operation::Other => false,
    }
}

async fn make_book(db: &loco_orm::Transaction<'_>, name: &str) -> Book {
    Book::new()
        .set(Book::name, name)
        .create()
        .on(db)
        .await
        .unwrap_or_else(|e| panic!("instrumentation: {e}"))
}

#[tokio::test]
async fn instrumentation__test_payload_name_on_load() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    make_book(&tx, "test book").await;
    let log = subscribe(cx.db());
    Book::first()
        .on(&tx)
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
        .set(Book::name, "test book")
        .set(Book::format, "paperback")
        .create()
        .on(&tx)
        .await
        .unwrap_or_else(|e| panic!("instrumentation: {e}"));
    let log = subscribe(cx.db());
    book.change()
        .set(Book::format, "ebook")
        .update()
        .on(&tx)
        .await
        .unwrap_or_else(|e| panic!("instrumentation: {e}"));
    let seen = drain(&log);
    let name = first_of(&seen, Operation::Update).map(payload_name::<Book>);
    check("L38", &name);
}

#[tokio::test]
async fn instrumentation__test_payload_name_on_update_all() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let log = subscribe(cx.db());
    Book::query()
        .all_rows()
        .change()
        .set(Book::format, "ebook")
        .update_all()
        .on(&tx)
        .await
        .unwrap_or_else(|e| panic!("instrumentation: {e}"));
    let seen = drain(&log);
    check(
        "L45",
        &first_of(&seen, Operation::Update).map(payload_name::<Book>),
    );
}

#[tokio::test]
async fn instrumentation__test_payload_name_on_eager_load() {
    // `HyBook` is `Book` with `belongs_to :author`; the oracle's name is the Rails class.
    use loco_orm_conformance::ar::assoc::hy::HyBook;
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let log = subscribe(cx.db());
    HyBook::query()
        .eager_load(HyBook::author)
        .all()
        .on(&tx)
        .await
        .unwrap_or_else(|e| panic!("instrumentation: {e}"));
    let seen = drain(&log);
    check(
        "L51",
        &first_of(&seen, Operation::Select)
            .map(|s| payload_name::<HyBook>(s).replace("HyBook", "Book")),
    );
}

#[tokio::test]
async fn instrumentation__test_payload_name_on_destroy() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let book = make_book(&tx, "test book").await;
    let log = subscribe(cx.db());
    book.destroy()
        .on(&tx)
        .await
        .unwrap_or_else(|e| panic!("instrumentation: {e}"));
    let seen = drain(&log);
    let name = first_of(&seen, Operation::Delete).map(payload_name::<Book>);
    check("L60", &name);
}

#[tokio::test]
async fn instrumentation__test_payload_name_on_delete_all() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let log = subscribe(cx.db());
    Book::query()
        .all_rows()
        .delete_all()
        .on(&tx)
        .await
        .unwrap_or_else(|e| panic!("instrumentation: {e}"));
    let seen = drain(&log);
    check(
        "L67",
        &first_of(&seen, Operation::Delete).map(payload_name::<Book>),
    );
}

#[tokio::test]
async fn instrumentation__test_payload_name_on_pluck() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let log = subscribe(cx.db());
    Book::query()
        .select(Book::name)
        .all()
        .on(&tx)
        .await
        .unwrap_or_else(|e| panic!("instrumentation: {e}"));
    let seen = drain(&log);
    check(
        "L74",
        &first_of(&seen, Operation::Select).map(payload_name::<Book>),
    );
}

#[tokio::test]
async fn instrumentation__test_payload_name_on_count() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let log = subscribe(cx.db());
    Book::query()
        .count()
        .on(&tx)
        .await
        .unwrap_or_else(|e| panic!("instrumentation: {e}"));
    let seen = drain(&log);
    check(
        "L81",
        &first_of(&seen, Operation::Select).map(payload_name::<Book>),
    );
}

#[tokio::test]
async fn instrumentation__test_payload_name_on_grouped_count() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let log = subscribe(cx.db());
    Book::query()
        .group(Book::status)
        .select((Book::status, loco_orm::expr::count()))
        .all()
        .on(&tx)
        .await
        .unwrap_or_else(|e| panic!("instrumentation: {e}"));
    let seen = drain(&log);
    check(
        "L88",
        &first_of(&seen, Operation::Select).map(payload_name::<Book>),
    );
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
        .all()
        .on(&tx)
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
        .all()
        .on(&tx)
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
        .all()
        .on(&tx)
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
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    make_book(&tx, "row count book").await;
    let log = subscribe(cx.db());
    let cache = Cached::new(&tx);
    Book::first()
        .on(&cache)
        .await
        .unwrap_or_else(|e| panic!("instrumentation: {e}"));
    Book::first()
        .on(&cache)
        .await
        .unwrap_or_else(|e| panic!("instrumentation: {e}"));
    let seen: Vec<Seen> = drain(&log)
        .into_iter()
        .filter(|s| s.operation == Operation::Select)
        .collect();
    check("L131", &seen.len());
    check("L132", &seen.first().and_then(|s| s.cached.then_some(true)));
    check("L133", &seen.get(1).and_then(|s| s.cached.then_some(true)));
    check("L134", &seen.first().and_then(|s| s.returned));
    check("L135", &seen.get(1).and_then(|s| s.returned));
}

#[tokio::test]
async fn instrumentation__test_payload_connection_with_query_cache_disabled() {
    let cx = Cx::new(&[]).await;
    let log = subscribe(cx.db());
    Book::first()
        .on(cx.db())
        .await
        .unwrap_or_else(|e| panic!("instrumentation: {e}"));
    // `assert_notification("sql.active_record", connection: ClothingItem.lease_connection)`: an event
    // whose connection is the model's pool.
    let pool = cx.db().pool_id(loco_orm::Role::Writing);
    let matching: Vec<Seen> = drain(&log).into_iter().filter(|s| s.pool == pool).collect();
    check_held("L139", &["refute_empty"], !matching.is_empty());
    check_held("L139", &["refute_nil"], !matching.is_empty());
}

#[tokio::test]
async fn instrumentation__test_payload_connection_with_query_cache_enabled() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let log = subscribe(cx.db());
    let cache = Cached::new(&tx);
    Book::first()
        .on(&cache)
        .await
        .unwrap_or_else(|e| panic!("instrumentation: {e}"));
    Book::first()
        .on(&cache)
        .await
        .unwrap_or_else(|e| panic!("instrumentation: {e}"));
    let pool = cx.db().pool_id(loco_orm::Role::Writing);
    let seen: Vec<Seen> = drain(&log)
        .into_iter()
        .filter(|s| s.operation == Operation::Select)
        .collect();
    check("L154", &seen.len());
    check_held(
        "L155",
        &["assert_equal"],
        seen.first().is_some_and(|s| s.pool == pool),
    );
    check_held(
        "L156",
        &["assert_equal"],
        seen.get(1).is_some_and(|s| s.pool == pool),
    );
}

#[tokio::test]
async fn instrumentation__test_payload_affected_rows() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let log = subscribe(cx.db());
    let rows = ["One", "Two", "Three", "Four"].map(|n| Book::new().set(Book::name, n));
    Book::insert_all(rows)
        .run()
        .on(&tx)
        .await
        .unwrap_or_else(|e| panic!("instrumentation: {e}"));
    Book::query()
        .filter(Book::name.in_list(["One", "Two", "Three"]))
        .select(Book::id)
        .all()
        .on(&tx)
        .await
        .unwrap_or_else(|e| panic!("instrumentation: {e}"));
    Book::query()
        .filter(Book::name.in_list(["One", "Two", "Three"]))
        .change()
        .set(Book::status, Some(2))
        .update_all()
        .on(&tx)
        .await
        .unwrap_or_else(|e| panic!("instrumentation: {e}"));
    for _ in 0..2 {
        Book::query()
            .filter(Book::name.in_list(["Three", "Four"]))
            .delete_all()
            .on(&tx)
            .await
            .unwrap_or_else(|e| panic!("instrumentation: {e}"));
    }
    let seen: Vec<Seen> = drain(&log)
        .into_iter()
        .filter(|s| s.operation != Operation::Transaction)
        .collect();
    let affected: Vec<Option<u64>> = seen.iter().map(|s| s.affected).collect();
    check("L179", &affected.first().copied().flatten());
    // `assert_not_equal first, second`: Rails' value for the read is 0 on SQLite and its row
    // count on PostgreSQL; a loco-orm read reports `rows_returned`, and `rows_affected` is `None`.
    check_held(
        "L180",
        &["refute_equal"],
        affected.len() == 5 && affected[0] != affected[1],
    );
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
        .set(HbLesson::name, "Algebra")
        .create()
        .on(&tx)
        .await
        .unwrap_or_else(|e| panic!("instrumentation: {e}"));
    lesson
        .assoc(HbLesson::students)
        .create(HbStudent::new().set(HbStudent::name, "Jim"))
        .on(&tx)
        .await
        .unwrap_or_else(|e| panic!("instrumentation: {e}"));
    HbStudent::query()
        .all_rows()
        .delete_all()
        .on(&tx)
        .await
        .unwrap_or_else(|e| panic!("instrumentation: {e}"));
    let seen: Vec<Seen> = drain(&log)
        .into_iter()
        .filter(|s| is_statement(s.operation))
        .collect();
    let counts: Vec<Option<u64>> = seen.iter().map(|s| s.affected.or(s.returned)).collect();
    check("L203", &counts.len());
    check("L204", &counts.get(3).copied().flatten());
}

#[tokio::test]
async fn instrumentation__test_no_instantiation_notification_when_no_records() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let author = AsAuthor::new()
        .set(AsAuthor::name, "David")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let seen: Arc<Mutex<Vec<usize>>> = Arc::default();
    let sink = Arc::clone(&seen);
    cx.db().on_instantiation(move |event| {
        sink.lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(event.record_count());
    });
    let none = AsAuthor::query()
        .filter(AsAuthor::id.eq(Id::new(0)))
        .all()
        .on(&tx)
        .await
        .unwrap();
    let books = author.related(AsAuthor::books).all().on(&tx).await.unwrap();
    drop((none, books));
    let events = seen.lock().unwrap_or_else(PoisonError::into_inner).clone();
    check("L210", &events);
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
        .count()
        .on(cx.db())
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
        .transaction::<_, _, loco_orm::Error>(async |tx| Book::query().count().on(tx).await)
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
    let cx = Cx::new(&["developers"]).await;
    let tx = cx.tx().await;
    let log = subscribe(cx.db());
    tx.schema()
        .tables()
        .await
        .unwrap_or_else(|e| panic!("instrumentation: {e}"));
    let seen = drain(&log);
    let schema: Vec<&Seen> = seen
        .iter()
        .filter(|s| s.name.as_deref() == Some("SCHEMA"))
        .collect();
    // Introspection was reported (`name: "SCHEMA"`), and the subscriber wrote nothing for it.
    check(
        "L42",
        &(!schema.is_empty() && schema.iter().all(|s| s.logged.is_none())),
    );
}

#[tokio::test]
async fn structured_event_subscriber__test_explain_statements_are_ignored() {
    let cx = Cx::new(&["developers"]).await;
    let tx = cx.tx().await;
    let log = subscribe(cx.db());
    DevH1::query()
        .explain()
        .on(&tx)
        .await
        .unwrap_or_else(|e| panic!("instrumentation: {e}"));
    let seen = drain(&log);
    let explain: Vec<&Seen> = seen
        .iter()
        .filter(|s| s.name.as_deref() == Some("EXPLAIN"))
        .collect();
    check(
        "L50",
        &(!explain.is_empty() && explain.iter().all(|s| s.logged.is_none())),
    );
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
    let (_, sql) = capture(DevH1::query().all().on(&tx)).await;
    let seen = drain(&log);
    check("L56", &reported(&seen, Operation::Select, DevH1::TABLE));
    check_sql("L56", &sql);
    let select = first_of(&seen, Operation::Select);
    // `name: "Developer Load"`.
    loco_orm_conformance::oracle::check_passes(
        "L56#0",
        select.and_then(|s| s.name.as_deref()) == Some("Developer Load"),
    );
    // `assert(event[:payload][:duration_ms] > 0)`.
    check("L63", &select.is_some_and(|s| s.elapsed > Duration::ZERO));
}

#[tokio::test]
async fn structured_event_subscriber__test_async_query() {
    let cx = Cx::new(&["developers"]).await;
    let log = subscribe(cx.db());
    // `subscriber.sql(Event.new(.., async: true))`: a statement a `load_async` handle ran, on a
    // connection it waited for.
    let mut loading = DevH1::query().load_async().on(cx.db()).await.unwrap();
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
    // `name: "Model Load"`, `lock_wait: 0.01`.
    let select = first_of(&seen, Operation::Select).unwrap();
    loco_orm_conformance::oracle::check_passes(
        "L69#0",
        select.name.as_deref() == Some("Developer Load") && select.lock_wait.is_some(),
    );
}

#[tokio::test]
async fn structured_event_subscriber__test_exists_query_logging() {
    let cx = Cx::new(&["developers"]).await;
    let tx = cx.tx().await;
    let log = subscribe(cx.db());
    DevH1::filter(DevH1::id.eq(Id::new(1)))
        .exists()
        .on(&tx)
        .await
        .unwrap_or_else(|e| panic!("instrumentation: {e}"));
    let seen = drain(&log);
    let named = seen.iter().any(|s| {
        s.name.as_deref() == Some("Developer Exists?")
            && s.sql.contains("FROM \"developers\"")
            && s.sql.starts_with("SELECT")
    });
    check("L79", &named);
}

#[tokio::test]
async fn structured_event_subscriber__test_cached_queries() {
    let cx = Cx::new(&["developers"]).await;
    let tx = cx.tx().await;
    let log = subscribe(cx.db());
    let cache = Cached::new(&tx);
    DevH1::query()
        .all()
        .on(&cache)
        .await
        .unwrap_or_else(|e| panic!("instrumentation: {e}"));
    DevH1::query()
        .all()
        .on(&cache)
        .await
        .unwrap_or_else(|e| panic!("instrumentation: {e}"));
    let seen = drain(&log);
    let hit = seen.iter().any(|s| {
        s.name.as_deref() == Some("Developer Load")
            && s.cached
            && s.sql.contains("FROM \"developers\"")
    });
    check("L88", &hit);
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
            .all()
            .on(&tx),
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
    // The pairs `["id", 1]`: each value beside its column's name, as the log line writes them.
    let line = first_of(&seen, Operation::Select)
        .and_then(|s| s.logged.clone())
        .unwrap_or_default();
    loco_orm_conformance::oracle::check_passes(
        "L102#0",
        line.contains(r#"[["id", 1], ["id", 2], ["id", 3], ["id", 4], ["id", 5]]"#),
    );
    check_sql("L102", &sql);
}

#[tokio::test]
async fn structured_event_subscriber__test_binary_data_is_not_logged() {
    use loco_orm_conformance::models::Binary;
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let log = subscribe(cx.db());
    Binary::new()
        .set(Binary::data, b"some binary data".to_vec())
        .create()
        .on(&tx)
        .await
        .unwrap_or_else(|e| panic!("instrumentation: {e}"));
    let seen = drain(&log);
    let insert = first_of(&seen, Operation::Insert);
    let named = insert.and_then(|s| s.logged.clone());
    check(
        "L110",
        &named.is_some_and(|line| line.contains("[[\"data\", \"<16 bytes of binary data>\"]]")),
    );
}

#[tokio::test]
async fn structured_event_subscriber__test_binary_data_hash() {
    use loco_orm_conformance::models::Binary;
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let log = subscribe(cx.db());
    // Rails is given the Hash `{ a: 1 }` and stores its `to_s`, `{:a=>1}`. A binary field takes bytes, so the test gives it that
    // text's: that a Hash is made into text is not checked, that seven bytes are reported by their number is.
    Binary::new()
        .set(Binary::data, b"{:a=>1}".to_vec())
        .create()
        .on(&tx)
        .await
        .unwrap_or_else(|e| panic!("instrumentation: {e}"));
    let seen = drain(&log);
    let insert = first_of(&seen, Operation::Insert);
    check(
        "L118",
        &insert
            .and_then(|s| s.name.clone())
            .as_deref()
            .map(|n| n == "Binary Create"),
    );
    let line = insert.and_then(|s| s.logged.clone()).unwrap_or_default();
    check(
        "L124",
        &line
            .split("[[\"")
            .nth(1)
            .and_then(|rest| rest.split('"').next()),
    );
    check_match("L125", &line, r"<(6|7) bytes of binary data>");
}

// ---- log_subscriber_test.rb ---------------------------------------------------------------------

#[tokio::test]
async fn log_subscriber__test_basic_query_logging() {
    let cx = Cx::new(&["developers"]).await;
    let tx = cx.tx().await;
    let (_guard, lines) = install_logger(cx.db(), tracing::Level::DEBUG);
    DevH1::query()
        .all()
        .on(&tx)
        .await
        .unwrap_or_else(|e| panic!("instrumentation: {e}"));
    let logged = debugs(&lines);
    check("L85", &logged.len());
    let last = logged.last().cloned().unwrap_or_default();
    check_match("L86", &last, "Developer Load");
    check_match("L87", &last, r"(?i)SELECT .*?FROM .?developers.?");
}

#[tokio::test]
async fn log_subscriber__test_exists_query_logging() {
    let cx = Cx::new(&["developers"]).await;
    let tx = cx.tx().await;
    let (_guard, lines) = install_logger(cx.db(), tracing::Level::DEBUG);
    DevH1::filter(DevH1::id.eq(Id::new(1)))
        .exists()
        .on(&tx)
        .await
        .unwrap_or_else(|e| panic!("instrumentation: {e}"));
    let logged = debugs(&lines);
    check("L187", &logged.len());
    let last = logged.last().cloned().unwrap_or_default();
    check_match("L188", &last, "Developer Exists");
    check_match("L189", &last, r"(?i)SELECT .*?FROM .?developers.?");
}

#[tokio::test]
async fn log_subscriber__test_cached_queries() {
    let cx = Cx::new(&["developers"]).await;
    let tx = cx.tx().await;
    let (_guard, lines) = install_logger(cx.db(), tracing::Level::DEBUG);
    let cache = Cached::new(&tx);
    DevH1::query()
        .all()
        .on(&cache)
        .await
        .unwrap_or_else(|e| panic!("instrumentation: {e}"));
    DevH1::query()
        .all()
        .on(&cache)
        .await
        .unwrap_or_else(|e| panic!("instrumentation: {e}"));
    let logged = debugs(&lines);
    check("L228", &logged.len());
    let last = logged.last().cloned().unwrap_or_default();
    check_match("L229", &last, "CACHE");
    check_match("L230", &last, r"(?i)SELECT .*?FROM .?developers.?");
}

#[tokio::test]
async fn log_subscriber__test_basic_query_doesnt_log_when_level_is_not_debug() {
    let cx = Cx::new(&["developers"]).await;
    let tx = cx.tx().await;
    let (_guard, lines) = install_logger(cx.db(), tracing::Level::INFO);
    DevH1::query()
        .all()
        .on(&tx)
        .await
        .unwrap_or_else(|e| panic!("instrumentation: {e}"));
    check("L237", &debugs(&lines).len());
}

#[tokio::test]
async fn log_subscriber__test_cached_queries_doesnt_log_when_level_is_not_debug() {
    let cx = Cx::new(&["developers"]).await;
    let tx = cx.tx().await;
    let (_guard, lines) = install_logger(cx.db(), tracing::Level::INFO);
    let cache = Cached::new(&tx);
    DevH1::query()
        .all()
        .on(&cache)
        .await
        .unwrap_or_else(|e| panic!("instrumentation: {e}"));
    DevH1::query()
        .all()
        .on(&cache)
        .await
        .unwrap_or_else(|e| panic!("instrumentation: {e}"));
    check("L247", &debugs(&lines).len());
}

#[tokio::test]
async fn log_subscriber__test_where_in_binds_logging_include_attribute_names() {
    let cx = Cx::new(&["developers"]).await;
    let tx = cx.tx().await;
    let (_guard, lines) = install_logger(cx.db(), tracing::Level::DEBUG);
    let ids = [1_i64, 2, 3, 4, 5].map(Id::new);
    DevH1::query()
        .filter(DevH1::id.in_list(ids))
        .all()
        .on(&tx)
        .await
        .unwrap_or_else(|e| panic!("instrumentation: {e}"));
    let last = debugs(&lines).last().cloned().unwrap_or_default();
    check_match(
        "L254",
        &last,
        r#"\["id", 1\], \["id", 2\], \["id", 3\], \["id", 4\], \["id", 5\]"#,
    );
}

#[tokio::test]
async fn log_subscriber__test_binary_data_is_not_logged() {
    use loco_orm_conformance::models::Binary;
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let (_guard, lines) = install_logger(cx.db(), tracing::Level::DEBUG);
    Binary::new()
        .set(Binary::data, b"some binary data".to_vec())
        .create()
        .on(&tx)
        .await
        .unwrap_or_else(|e| panic!("instrumentation: {e}"));
    check_match(
        "L260",
        &debugs(&lines).join(""),
        "<16 bytes of binary data>",
    );
}

#[tokio::test]
async fn log_subscriber__test_binary_data_hash() {
    use loco_orm_conformance::models::Binary;
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let (_guard, lines) = install_logger(cx.db(), tracing::Level::DEBUG);
    // `{ a: 1 }` is stored as the text `{:a=>1}`: seven bytes.
    Binary::new()
        .set(Binary::data, b"{:a=>1}".to_vec())
        .create()
        .on(&tx)
        .await
        .unwrap_or_else(|e| panic!("instrumentation: {e}"));
    check_match(
        "L266",
        &debugs(&lines).join(""),
        r"<(6|7) bytes of binary data>",
    );
}

// ---- log_subscriber_test.rb: the statements Rails fabricates an `Event` for (D397) ------------

/// `logger.sql(Event.new(0.9, sql: "hi mom!"))`, then with `name: "foo"`, then `name: "SCHEMA"`:
/// real statements stand in for the fabricated events. A raw statement (no model name), a model
/// statement, and introspection (`SCHEMA`); the subscriber writes a line for the first two only.
#[tokio::test]
async fn log_subscriber__test_schema_statements_are_ignored() {
    let cx = Cx::new(&["developers"]).await;
    let tx = cx.tx().await;
    let (_guard, lines) = install_logger(cx.db(), tracing::Level::DEBUG);
    check("L64", &debugs(&lines).len());

    loco_orm::raw::query::<(i64,)>("SELECT 1")
        .all()
        .on(&tx)
        .await
        .unwrap_or_else(|e| panic!("instrumentation: {e}"));
    check("L67", &debugs(&lines).len());

    DevH1::query()
        .all()
        .on(&tx)
        .await
        .unwrap_or_else(|e| panic!("instrumentation: {e}"));
    check("L70", &debugs(&lines).len());

    tx.schema()
        .tables()
        .await
        .unwrap_or_else(|e| panic!("instrumentation: {e}"));
    check("L73", &debugs(&lines).len());
}

/// `logger.sql(Event.new(0.9, sql: "ruby   rails"))`: the statement text is logged as sent,
/// runs of spaces intact.
#[tokio::test]
async fn log_subscriber__test_sql_statements_are_not_squeezed() {
    let cx = Cx::new(&["developers"]).await;
    let tx = cx.tx().await;
    let (_guard, lines) = install_logger(cx.db(), tracing::Level::DEBUG);
    loco_orm::raw::query::<(i64,)>("SELECT   1   AS  ruby   ")
        .all()
        .on(&tx)
        .await
        .unwrap_or_else(|e| panic!("instrumentation: {e}"));
    let first = debugs(&lines).first().cloned().unwrap_or_default();
    check_match("L79", &first, "SELECT   1   AS  ruby   ");
}

// Rows that were `na(R13)` (unit XN, D3303): `ActiveRecord::Base.benchmark`.

/// Every line the logger collected, one per line of text.
fn log_text(lines: &Lines) -> String {
    lines
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .iter()
        .fold(String::new(), |all, (_, line)| all + &format!("{line}\n"))
}

#[tokio::test]
async fn base__test_benchmark_with_log_level() {
    use loco_orm::exec::benchmark;
    let cx = Cx::new(&["topics"]).await;
    let (_guard, lines) = install_logger(cx.db(), tracing::Level::WARN);
    let topic_count = || async { Topic::count().on(cx.db()).await.unwrap() };
    // `benchmark` hands back the value of its block.
    let expected = topic_count().await;
    let debug = benchmark("Debug Topic Count", tracing::Level::DEBUG, topic_count()).await;
    let warn = benchmark("Warn Topic Count", tracing::Level::WARN, topic_count()).await;
    let error = benchmark("Error Topic Count", tracing::Level::ERROR, topic_count()).await;
    let text = if [debug, warn, error] == [expected; 3] {
        log_text(&lines)
    } else {
        String::new()
    };
    check_match("L1474", &text, "Debug Topic Count");
    check_match("L1475", &text, "Warn Topic Count");
    check_match("L1476", &text, "Error Topic Count");
}

#[tokio::test]
async fn base__test_benchmark_with_use_silence() {
    use loco_orm::exec::{benchmark, SQL_LOG_TARGET};
    let cx = Cx::new(&[]).await;
    let (_guard, lines) = install_logger(cx.db(), tracing::Level::DEBUG);
    benchmark("Logging", tracing::Level::DEBUG, async {
        tracing::debug!(target: SQL_LOG_TARGET, "Quiet");
    })
    .await;
    check_match("L1487", &log_text(&lines), "Quiet");
}
