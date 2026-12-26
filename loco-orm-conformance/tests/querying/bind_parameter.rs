//! `bind_parameter_test.rb` (unit Z1, D131): the rows that observe statements and their binds.
//!
//! The `sql.active_record` subscriber (`LogListener`) is `Db::on_statement`: its
//! [`StatementEvent`] carries the SQL and the typed bound values, so `payload[:binds]`
//! is `event.binds()`. Rails' `QueryAttribute` is an opaque Ruby object in the trace.
//!
//! The rows that read the log line (`test_logs_*`, `test_binds_with_filtered_attributes`) are in
//! `bind_parameter_st.rs`.

use std::sync::{Arc, Mutex};

use loco_orm::Value;
use loco_orm_conformance::fixtures::topics;
use loco_orm_conformance::models::{Author, Topic};
use loco_orm_conformance::oracle::unchecked;
use loco_orm_conformance::oracle::{check_held, Dialect as OracleDialect};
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
        OracleDialect::Sqlite => "?",
        OracleDialect::Postgres => "$1",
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

/// `assert_bind_params_to_sql`: each list as the SQL (`to_sql`) and as the rows found. `prepared` is
/// whether the statement keeps its values apart. `9223372036854775808` is no `i64`, so the second
/// list is the three ids alone.
async fn bind_params_to_sql(cx: &Cx, db: &impl loco_orm::Executor, prepared: bool) {
    let dialect = match cx.dialect() {
        OracleDialect::Sqlite => loco_orm::Dialect::Sqlite,
        OracleDialect::Postgres => loco_orm::Dialect::Postgres,
    };
    // Rails selects `"authors".*`; the relation lists its columns (star-vs-columns).
    let star = |sql: &str| {
        format!(
            "SELECT \"authors\".*{}",
            &sql[sql.find(" FROM ").unwrap()..]
        )
    };
    let to_sql = |authors: &Query<Author>| {
        star(&if prepared {
            authors.to_sql(dialect).unwrap()
        } else {
            authors.to_sql_inline(dialect).unwrap()
        })
    };
    // `assert_queries_match(sql)`: the one statement sent is the text of `to_sql`.
    let sent = |key: &str, authors: &str, sql: &loco_orm_conformance::sql::Sql| {
        check_held(key, &["assert_queries_match"], star(sql.only()) == authors);
    };
    let ids = [1_i64, 2, 3].map(Id::<Author>::new);

    // `where(id: [1, 2, 3, nil])`
    let authors = Author::filter(Author::id.in_list(ids) | Author::id.is_null());
    let text = to_sql(&authors);
    check("L216", &text);
    let (rows, sql) = capture(authors.all().on(db)).await;
    sent("L217", &text, &sql);
    check("L217/0:assert_equal", &rows.unwrap().len());

    let authors = Author::filter(Author::id.in_list(ids));
    check("L230", &to_sql(&authors));
    let (rows, sql) = capture(authors.all().on(db)).await;
    check_sql("L231", &sql);
    check("L231/0:assert_equal", &rows.unwrap().len());

    // `Arel.sql("SELECT .. IN (?)", [1, 2, 3])`: a raw condition whose `?` takes the list.
    let authors = Author::filter(
        loco_orm::raw::condition("\"authors\".\"id\" IN (?)").bind_list([1_i64, 2, 3]),
    );
    let text = to_sql(&authors);
    // A raw condition is put in parentheses, as Rails' `where("..")` is; `Arel.sql` is the whole statement.
    let bare = text.replacen("WHERE (", "WHERE ", 1);
    check("L250", &bare.strip_suffix(')').unwrap());
    let (rows, sql) = capture(authors.all().on(db)).await;
    sent("L251", &text, &sql);
    check("L251/0:assert_equal", &rows.unwrap().len());
}

#[tokio::test]
async fn bind_parameter__test_bind_params_to_sql_with_prepared_statements() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    bind_params_to_sql(&cx, &tx, true).await;
}

/// `unprepared_statement { assert_bind_params_to_sql }`: the same statements with the values written
/// into the SQL (D2146).
#[tokio::test]
async fn bind_parameter__test_bind_params_to_sql_with_unprepared_statements() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    Box::pin(
        cx.db()
            .unprepared_statement(bind_params_to_sql(&cx, &tx, false)),
    )
    .await;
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

/// `assert_includes statement_cache, to_sql_key(..)`.
fn is_cached(cx: &Cx, sql: &str) -> bool {
    cx.db()
        .prepared_statements()
        .iter()
        .any(|held| held.as_str() == sql)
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
    check_held("L42", &["assert_includes"], is_cached(&cx, sql.only()));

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
    check_held("L55", &["assert_includes"], is_cached(&cx, sql.only()));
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

    check_held(
        "L67",
        &["assert_includes"],
        is_cached(&cx, topic_sql.only()),
    );
    check_held(
        "L70",
        &["assert_includes"],
        is_cached(&cx, reply_sql.only()),
    );
    // `SillyReply.where(id: 2).limit(1)` is the same statement `find` sent.
    let (_, replies) = capture(
        MiSillyReply::filter(MiSillyReply::id.eq(Id::new(2)))
            .limit(1)
            .all()
            .on(&tx),
    )
    .await;
    check_held("L73", &["assert_includes"], is_cached(&cx, replies.only()));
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

    check_held(
        "L83",
        &["assert_includes"],
        is_cached(&cx, topic_sql.only()),
    );
    check_held(
        "L86",
        &["assert_includes"],
        is_cached(&cx, reply_sql.only()),
    );
    let (_, replies) = capture(
        MiSillyReply::filter(MiSillyReply::id.eq(Id::new(2)))
            .limit(1)
            .all()
            .on(&tx),
    )
    .await;
    check_held("L89", &["assert_includes"], is_cached(&cx, replies.only()));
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
    check_held("L105", &["assert_includes"], is_cached(&cx, sql.only()));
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

/// The adapter's `bind_params_length`.
fn bind_params_length(cx: &Cx) -> i64 {
    match cx.dialect() {
        OracleDialect::Sqlite => 999,
        OracleDialect::Postgres => 65_535,
    }
}

/// Rails appends `2**63`, which is not an integer a bigint column holds and so matches nothing. An `Id`
/// is an `i64`: that element cannot be written, and the list is the `bind_params_length` ids alone.
#[tokio::test]
async fn bind_parameter__test_too_many_binds() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    too_many_binds(&tx, bind_params_length(&cx), ["L112", "L115"]).await;
}

/// `enable_query_cache!`: the same reads through `Cached`, with one more id than a statement binds.
#[tokio::test]
async fn bind_parameter__test_too_many_binds_with_query_cache() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let cached = loco_orm::Cached::new(&tx);
    too_many_binds(&cached, bind_params_length(&cx) + 1, ["L123", "L126"]).await;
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
    check_held(
        "L97",
        &["refute_includes"],
        !registry(&cx).lines().any(|line| line == sql.only()),
    );
}
