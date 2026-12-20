//! `bind_parameter_test.rb` (unit Z1, D131): the rows that observe statements and their binds.
//!
//! The `sql.active_record` subscriber (`LogListener`) is `Db::on_statement`: its
//! [`StatementEvent`] carries the SQL and the typed bound values, so `payload[:binds]`
//! is `event.binds()`. Rails' `QueryAttribute` is an opaque Ruby object in the trace.
//!
//! Not ported, with the reason (D131):
//! - `test_logs_binds_after_type_cast`, `test_logs_unnamed_binds`,
//!   `test_binds_with_filtered_attributes` assert the text of Rails' `LogSubscriber`
//!   line and `filter_attributes`; loco-orm has no log formatter (R14), the binds are
//!   typed values on the event instead.
//! - `test_bind_params_to_sql_with_unprepared_statements` and
//!   `test_nested_unprepared_statements`: `unprepared_statement` switches the adapter to
//!   inline literals; loco-orm always sends bound parameters (R17).

use std::sync::{Arc, Mutex};

use loco_orm::Value;
use loco_orm_conformance::fixtures::topics;
use loco_orm_conformance::models::{Author, Topic};
use loco_orm_conformance::prelude::*;

const FIXTURES: &[&str] = &["topics", "authors", "author_addresses", "posts"];

type Seen = Arc<Mutex<Vec<(String, Vec<Value>)>>>;

/// `ActiveSupport::Notifications.subscribe("sql.active_record", LogListener.new)`.
fn listen(cx: &Cx) -> Seen {
    let seen = Seen::default();
    let sink = Arc::clone(&seen);
    cx.db().on_statement(move |e| {
        // Never panic in the listener: it also runs while a failed check unwinds (the
        // transaction's rollback), and a second panic there aborts the whole test binary.
        if let Ok(mut all) = sink.lock() {
            all.push((e.sql().to_owned(), e.binds().to_vec()));
        }
    });
    seen
}

#[tokio::test]
#[allow(
    clippy::significant_drop_tightening,
    reason = "the guard or handle owns the test resource for the whole test body"
)]
async fn bind_parameter__test_binds_are_logged() {
    // `exec_query("select * from topics where id = ?", "SQL", [QueryAttribute("id", 1)])`, then
    // `assert_equal binds, message[:binds]`: the oracle keeps each bind as `[name, value]`; the
    // event's binds are the typed values, in order, and the bind's name is the column it feeds.
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let seen = listen(&cx);
    let marker = match cx.dialect() {
        loco_orm_conformance::oracle::Dialect::Sqlite => "?",
        loco_orm_conformance::oracle::Dialect::Postgres => "$1",
    };
    let sql = format!("select * from topics where id = {marker}");
    loco_orm::raw::query::<(i64,)>(&sql.replace('*', "id"))
        .bind(1_i64)
        .all()
        .on(&tx)
        .await
        .unwrap();
    // Copy out and release the lock before `check`, so a mismatch cannot poison it.
    let binds = {
        let seen = seen.lock().unwrap();
        let (_, binds) = seen
            .iter()
            .find(|(s, _)| s.contains("from topics where id"))
            .expect("the statement was observed");
        binds.clone()
    };
    let named: Vec<(&str, i64)> = binds
        .iter()
        .map(|v| ("id", v.as_i64().expect("an integer bind")))
        .collect();
    check("L145", &named);
}

#[tokio::test]
async fn bind_parameter__test_find_one_uses_binds() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (found, sql) = capture(Topic::find(Id::new(topics::FIRST)).on(&tx)).await;
    found.unwrap();
    check_sql("L151", &sql);
    // `message = calls.find { |args| args[4][:binds].any? { |attr| attr.value == 1 } }`:
    // `check_sql` compares the statement together with its binds ([1, 1]).
}

/// Only the `IN (?, ?, ?)` shape (`L230`, `L231`) is ported. `id IS NULL` (`L216`, `L217`)
/// cannot be written on a NOT NULL `Id` column, an id beyond a bigint (`9223372036854775808`)
/// is not an `i64`, and the raw `Arel.sql("... IN (?)", [1, 2, 3])` (`L250`) has no
/// loco-orm counterpart (raw SQL takes no array bind).
#[tokio::test]
async fn bind_parameter__test_bind_params_to_sql_with_prepared_statements() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let ids = [1_i64, 2, 3].map(Id::<Author>::new);
    let authors = Author::filter(Author::id.in_list(ids));
    let (rows, sql) = capture(authors.all().on(&tx)).await;
    check_sql("L231", &sql);
    rows.unwrap();
}

/// `unprepared_statement { assert_bind_params_to_sql }`: the same statement with the values written into
/// the SQL (D2146); the same lines as the prepared row are ported.
#[tokio::test]
async fn bind_parameter__test_bind_params_to_sql_with_unprepared_statements() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let ids = [1_i64, 2, 3].map(Id::<Author>::new);
    let authors = Author::filter(Author::id.in_list(ids));
    let (rows, sql) = Box::pin(cx.db().unprepared_statement(capture(authors.all().on(&tx)))).await;
    check_sql("L231", &sql);
    rows.unwrap();
}

// ---- more binds than a statement takes (unit HY, D242) -------------------------------------------

// ---- the adapter's prepared-statement registry (D407) -------------------------------------------
//
// Rails' `statement_cache` is the adapter's registry of prepared statements, keyed by the SQL as
// sent; `Db::prepared_statements()` is that registry and `Db::clear_statement_cache()` is
// `clear_cache!`. `to_sql_key(relation.arel)` is the statement the relation sent, which the
// capture gives; the registry holds it exactly when the statement was sent since the last clear.

/// The registry as one line per statement, to look a statement up with `check_match`.
fn registry(cx: &Cx) -> String {
    cx.db().prepared_statements().join("\n")
}

/// `to_sql_key(...)`: the whole statement, as a pattern.
fn key(sql: &str) -> String {
    format!("^{}$", regex::escape(sql))
}

#[tokio::test]
async fn bind_parameter__test_statement_cache() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    cx.db().clear_statement_cache().await;

    let topics = Topic::filter(Topic::id.eq(Id::new(topics::FIRST)));
    let (rows, sql) = capture(topics.clone().all().on(&tx)).await;
    let ids: Vec<i64> = rows.unwrap().iter().map(|t| *t.id.get()).collect();
    check("L41", &ids);
    check_match("L42", &registry(&cx), &key(sql.only()));

    cx.db().clear_statement_cache().await;
    check_match("L46", &registry(&cx), &key(sql.only()));
}

#[tokio::test]
async fn bind_parameter__test_statement_cache_with_query_cache() {
    // `enable_query_cache!`: the reads go through `Cached`, which still sends the first one.
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let cached = loco_orm::Cached::new(&tx);
    cx.db().clear_statement_cache().await;

    let topics = Topic::filter(Topic::id.eq(Id::new(topics::FIRST)));
    let (rows, sql) = capture(topics.clone().all().on(&cached)).await;
    let ids: Vec<i64> = rows.unwrap().iter().map(|t| *t.id.get()).collect();
    check("L54", &ids);
    check_match("L55", &registry(&cx), &key(sql.only()));
}

#[tokio::test]
async fn bind_parameter__test_statement_cache_with_find() {
    use loco_orm_conformance::ar::mi::MiSillyReply;
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    cx.db().clear_statement_cache().await;

    let (found, topic_sql) = capture(Topic::find(Id::new(topics::FIRST)).on(&tx)).await;
    check("L63", found.unwrap().id.get());
    let (missing, reply_sql) = capture(MiSillyReply::find(Id::new(2)).on(&tx)).await;
    check_err("L64", &missing);

    check_match("L67", &registry(&cx), &key(topic_sql.only()));
    check_match("L70", &registry(&cx), &key(reply_sql.only()));
    // `SillyReply.where(id: 2).limit(1)` is the same statement `find` sent.
    let (_, replies) = capture(
        MiSillyReply::filter(MiSillyReply::id.eq(Id::new(2)))
            .limit(1)
            .all()
            .on(&tx),
    )
    .await;
    check_match("L73", &registry(&cx), &key(replies.only()));
}

#[tokio::test]
async fn bind_parameter__test_statement_cache_with_find_by() {
    use loco_orm_conformance::ar::mi::MiSillyReply;
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    cx.db().clear_statement_cache().await;

    let (found, topic_sql) =
        capture(Topic::find_by(Topic::id.eq(Id::new(topics::FIRST))).on(&tx)).await;
    check("L79", &found.unwrap().map(|t| *t.id.get()));
    let (missing, reply_sql) =
        capture(MiSillyReply::find_by(MiSillyReply::id.eq(Id::new(2))).on(&tx)).await;
    // `find_by!`: the record, or `RecordNotFound`.
    let missing =
        missing.and_then(|row| row.ok_or_else(|| loco_orm::Error::not_found("SillyReply")));
    check_err("L80", &missing);

    check_match("L83", &registry(&cx), &key(topic_sql.only()));
    check_match("L86", &registry(&cx), &key(reply_sql.only()));
    let (_, replies) = capture(
        MiSillyReply::filter(MiSillyReply::id.eq(Id::new(2)))
            .limit(1)
            .all()
            .on(&tx),
    )
    .await;
    check_match("L89", &registry(&cx), &key(replies.only()));
}

#[tokio::test]
async fn bind_parameter__test_statement_cache_with_sql_string_literal() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    cx.db().clear_statement_cache().await;
    // `Topic.where("topics.id = ?", 1)` (unit XP, D3507): a raw condition with a bind is cached
    // like a typed one.
    let topics = Topic::filter(loco_orm::raw::condition("topics.id = ?").bind(1_i64));
    let (rows, sql) = capture(topics.all().on(&tx)).await;
    let ids: Vec<i64> = rows.unwrap().iter().map(|t| *t.id.get()).collect();
    check("L104", &ids);
    check_match("L105", &registry(&cx), &key(sql.only()));
}

/// `Topic.where(id: ids)` and `where.not(id: ids)` over more ids than a statement may bind: the count
/// of rows found (L112/L115 and L123/L126).
async fn too_many_binds(db: &impl loco_orm::Executor, len: i64, keys: [&str; 2]) {
    let ids: Vec<Id<Topic>> = (1..=len).map(Id::new).collect();
    let found = Topic::filter(Topic::id.in_list(ids.clone()))
        .count()
        .on(db)
        .await
        .unwrap();
    check(keys[0], &found);
    let others = Topic::filter(Topic::id.not_in_list(ids))
        .count()
        .on(db)
        .await
        .unwrap();
    check(keys[1], &others);
}

/// `bind_params_length` is 999 on SQLite; Rails appends `2**63`, which is not an integer a bigint column
/// holds and so matches nothing. An `Id` is an `i64`: that element cannot be written, and the list is the
/// 999 ids alone.
#[tokio::test]
async fn bind_parameter__test_too_many_binds() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    too_many_binds(&tx, 999, ["L112", "L115"]).await;
}

/// `enable_query_cache!`: the same reads through `Cached`, with one more id than a statement binds.
#[tokio::test]
async fn bind_parameter__test_too_many_binds_with_query_cache() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let cached = loco_orm::Cached::new(&tx);
    too_many_binds(&cached, 1000, ["L123", "L126"]).await;
}

#[tokio::test]
async fn bind_parameter__test_statement_cache_with_in_clause() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    cx.db().clear_statement_cache().await;

    // `Topic.where(id: [1, 3]).order(:id)`: a homogeneous `IN` list is not a prepared statement.
    let (rows, sql) = capture(
        Topic::filter(Topic::id.in_list([Id::new(1), Id::new(3)]))
            .order(Topic::id)
            .all()
            .on(&tx),
    )
    .await;
    let ids: Vec<i64> = rows.unwrap().iter().map(|t| *t.id.get()).collect();
    check("L96", &ids);
    loco_orm_conformance::oracle::check_held(
        "L97",
        &["refute_includes"],
        !registry(&cx).lines().any(|line| line == sql.only()),
    );
}
