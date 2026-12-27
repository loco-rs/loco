//! `query_logs_test.rb` (unit QL, D230): Rails' `ActiveRecord::QueryLogs` is `loco_orm::query_logs`,
//! configured on the test's own `Db` (`Db::set_query_logs`). Rails sets `QueryLogs.tags`,
//! `tags_formatter`, `prepend_comment` and `cache_query_log_tags` globally; here each test sets
//! them on its database. `ExecutionContext[:foo] = ..` is a `QueryContext` carried by a handle
//! (`Db::with_query_context`). `connection.execute(sql)` is `raw::execute(sql).run(&db)`.
//!
//! `assert_queries_match(pattern) { .. }` is two checks: the outer `check_match` of the
//! statements the block sent, and the helper's own `assert_operator matched.size >= 1`
//! (inner 1), whose value is how many statements matched.

use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::Arc;

use loco_orm::query_logs::{
    escape_comment, QueryContext, QueryLogs, Tag, TagFormat, TagName, TagValue,
};
use loco_orm::raw;
use loco_orm_conformance::ar::assoc::t1::Dashboard;
use loco_orm_conformance::oracle::check_match;
use loco_orm_conformance::prelude::*;

/// `fixtures :dashboards` (`query_logs_test.rb:6`).
const FIXTURES: &[&str] = &["dashboards"];

const FOO: TagName = TagName::new("foo");
const CUSTOM_STRING: TagName = TagName::new("custom_string");
const CUSTOM_PROC: TagName = TagName::new("custom_proc");
const ANOTHER_PROC: TagName = TagName::new("another_proc");
const CUSTOM_CONTEXT_PROC: TagName = TagName::new("custom_context_proc");
const TRACESTATE: TagName = TagName::new("tracestate");
const STRING: TagName = TagName::new("string");
const QUERY_COUNTER: TagName = TagName::new("query_counter");
const TEMPORARY: TagName = TagName::new("temporary");
const TEMPORARY_TAG: TagName = TagName::new("temporary_tag");
const EMPTY: TagName = TagName::new("empty");

/// The test `setup`: `taggings = { application: -> { "active_record" } }`; the tags are the
/// caller's.
fn logs() -> QueryLogs {
    QueryLogs::new().application("active_record")
}

/// `assert_queries_match(pattern)`: the statements the block sent must match, and the matching
/// count is the helper's recorded `assert_operator`.
#[track_caller]
fn matched(key: &str, sql: &Sql, pattern: &str) {
    check_match(key, &sql.statements.join("\n"), pattern);
    let re = regex::RegexBuilder::new(pattern)
        .multi_line(true)
        .build()
        .unwrap_or_else(|e| panic!("bad pattern {pattern}: {e}"));
    let count = sql.statements.iter().filter(|s| re.is_match(s)).count();
    check(&format!("{key}/1:assert_operator"), &count);
}

/// The statements a block sends, transaction control included: `capture` leaves `SAVEPOINT` and
/// `RELEASE` out, and these rows count exactly those (Rails' `assert_queries_match` sees them).
struct Everything(Arc<std::sync::Mutex<Vec<String>>>);

impl Everything {
    fn watch(db: &Db) -> Self {
        let seen = Arc::new(std::sync::Mutex::new(Vec::new()));
        let sink = Arc::clone(&seen);
        db.on_statement(move |event| {
            if let Ok(mut all) = sink.lock() {
                all.push(event.sql().trim().to_owned());
            }
        });
        Self(seen)
    }

    fn sql(&self) -> Sql {
        let statements = self.0.lock().map(|all| all.clone()).unwrap_or_default();
        Sql {
            binds: vec![Vec::new(); statements.len()],
            statements,
        }
    }
}

#[tokio::test]
async fn query_logs__test_escaping_good_comment() {
    let cx = Cx::new(FIXTURES).await;
    cx.db().clear_query_logs();
    check("L44", &escape_comment("app:foo"));
}

#[tokio::test]
async fn query_logs__test_escaping_good_comment_with_custom_separator() {
    let cx = Cx::new(FIXTURES).await;
    cx.db().clear_query_logs();
    check("L50", &escape_comment("app='foo'"));
}

#[tokio::test]
async fn query_logs__test_escaping_bad_comments() {
    let cx = Cx::new(FIXTURES).await;
    cx.db().clear_query_logs();
    check("L54", &escape_comment("*/; DROP TABLE USERS;/*"));
    check("L55", &escape_comment("**//; DROP TABLE USERS;/*"));
    check("L56", &escape_comment("* *//; DROP TABLE USERS;//* *"));
}

#[tokio::test]
async fn query_logs__test_basic_commenting() {
    let cx = Cx::new(FIXTURES).await;
    let db = cx.db();
    db.set_query_logs(logs().tag(Tag::Application));
    let (_, sql) = capture(raw::execute("select id from posts").run().on(db)).await;
    matched(
        "L62",
        &sql,
        r"select id from posts /\*application:active_record\*/$",
    );
}

#[tokio::test]
async fn query_logs__test_add_comments_to_beginning_of_query() {
    let cx = Cx::new(FIXTURES).await;
    let db = cx.db();
    db.set_query_logs(logs().tag(Tag::Application).prepend(true));
    let (_, sql) = capture(raw::execute("select id from posts").run().on(db)).await;
    matched(
        "L71",
        &sql,
        r"/\*application:active_record\*/ select id from posts$",
    );
}

#[tokio::test]
async fn query_logs__test_exists_is_commented() {
    let cx = Cx::isolated(FIXTURES).await;
    let db = cx.db();
    db.set_query_logs(logs().tag(Tag::Application));
    let (_, sql) = capture(Dashboard::query().exists().on(db)).await;
    matched("L78", &sql, r"/\*application:active_record\*/");
}

#[tokio::test]
async fn query_logs__test_delete_is_commented() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    cx.db().set_query_logs(logs().tag(Tag::Application));

    // `Dashboard.first` is outside the block; the block is the destroy, which Rails wraps in a
    // savepoint of the test transaction (3 commented statements: SAVEPOINT, DELETE, RELEASE).
    let record = Dashboard::query()
        .first()
        .on(&tx)
        .await
        .unwrap_or_else(|e| panic!("first: {e}"));
    let record = record.unwrap_or_else(|| panic!("no dashboard"));
    // Rails' implicit write transaction is a savepoint guard here: `begin_savepoint` sends
    // its `SAVEPOINT` at once (a closure block sends none for a single write, SPEC 12.10).
    let seen = Everything::watch(cx.db());
    let outcome: loco_orm::Result<()> = async {
        let sp = tx.begin_savepoint().await?;
        record.destroy().on(&sp).await?;
        sp.release().await
    }
    .await;
    outcome.unwrap_or_else(|e| panic!("destroy: {e}"));
    let sql = seen.sql();
    matched("L87", &sql, r"/\*application:active_record\*/");
}

#[tokio::test]
async fn query_logs__test_update_is_commented() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    cx.db().set_query_logs(logs().tag(Tag::Application));

    // The block is `Dashboard.first` then the save: SELECT, SAVEPOINT, UPDATE, RELEASE.
    let seen = Everything::watch(cx.db());
    let outcome: loco_orm::Result<()> = async {
        let record =
            Dashboard::query()
                .first()
                .on(&tx)
                .await?
                .ok_or(loco_orm::Error::NotFound {
                    model: "Dashboard",
                    lookup: None,
                })?;
        let sp = tx.begin_savepoint().await?;
        record
            .change()
            .set(Dashboard::name, "New name")
            .update()
            .on(&sp)
            .await?;
        sp.release().await
    }
    .await;
    outcome.unwrap_or_else(|e| panic!("save: {e}"));
    let sql = seen.sql();
    matched("L95", &sql, r"/\*application:active_record\*/");
}

#[tokio::test]
async fn query_logs__test_create_is_commented() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    cx.db().set_query_logs(logs().tag(Tag::Application));

    let seen = Everything::watch(cx.db());
    let outcome: loco_orm::Result<()> = async {
        let sp = tx.begin_savepoint().await?;
        Dashboard::new()
            .set(Dashboard::dashboard_id, "42")
            .set(Dashboard::name, "Another dashboard")
            .create()
            .on(&sp)
            .await?;
        sp.release().await
    }
    .await;
    outcome.unwrap_or_else(|e| panic!("create: {e}"));
    let sql = seen.sql();
    matched("L105", &sql, r"/\*application:active_record\*/");
}

#[tokio::test]
async fn query_logs__test_select_is_commented() {
    let cx = Cx::isolated(FIXTURES).await;
    let db = cx.db();
    db.set_query_logs(logs().tag(Tag::Application));
    let (_, sql) = capture(Dashboard::query().all().on(db)).await;
    matched("L113", &sql, r"/\*application:active_record\*/");
}

#[tokio::test]
async fn query_logs__test_retrieves_comment_from_cache_when_enabled_and_set() {
    let cx = Cx::new(FIXTURES).await;
    let db = cx.db();
    let counter = Arc::new(AtomicI64::new(0));
    let tag_counter = counter.clone();
    db.set_query_logs(logs().cache(true).tag(Tag::call(QUERY_COUNTER, move || {
        Some(TagValue::Int(
            tag_counter.fetch_add(1, Ordering::Relaxed) + 1,
        ))
    })));
    let (_, sql) = capture(raw::execute("SELECT 1").run().on(db)).await;
    matched("L123", &sql, r"^SELECT 1 /\*query_counter:1\*/$");
    let (_, sql) = capture(raw::execute("SELECT 1").run().on(db)).await;
    matched("L127", &sql, r"^SELECT 1 /\*query_counter:1\*/$");
}

#[tokio::test]
async fn query_logs__test_resets_cache_on_context_update() {
    let cx = Cx::new(FIXTURES).await;
    cx.db().set_query_logs(
        logs()
            .cache(true)
            .tag(Tag::from_context(TEMPORARY_TAG, |context| {
                context.get(TEMPORARY).cloned()
            })),
    );
    // `ExecutionContext[:temporary] = "value"`, then `= "new_value"`: each is a new handle.
    let first = cx
        .db()
        .with_query_context(QueryContext::new().with(TEMPORARY, "value"));
    let (_, sql) = capture(raw::execute("SELECT 1").run().on(&first)).await;
    matched("L137", &sql, r"^SELECT 1 /\*temporary_tag:value\*/$");
    // The second handle comes from the one that has made its comment.
    let second = first.with_query_context(QueryContext::new().with(TEMPORARY, "new_value"));
    let (_, sql) = capture(raw::execute("SELECT 1").run().on(&second)).await;
    matched("L143", &sql, r"^SELECT 1 /\*temporary_tag:new_value\*/$");
    // The first handle keeps its context.
    let (_, sql) = capture(raw::execute("SELECT 1").run().on(&first)).await;
    check_match(
        "L137#0",
        sql.only(),
        r"^SELECT 1 /\*temporary_tag:value\*/$",
    );
}

#[tokio::test]
async fn query_logs__test_default_tag_behavior() {
    let cx = Cx::isolated(FIXTURES).await;
    cx.db()
        .set_query_logs(logs().tag(Tag::Application).tag(Tag::context(FOO)));
    // `ExecutionContext.set(foo: "bar") do .. end`: the handle that carries it.
    let with_foo = cx
        .db()
        .with_query_context(QueryContext::new().with(FOO, "bar"));
    let (_, sql) = capture(Dashboard::query().first().on(&with_foo)).await;
    matched("L151", &sql, r"/\*application:active_record,foo:bar\*/");
    let (_, sql) = capture(Dashboard::query().first().on(cx.db())).await;
    matched("L155", &sql, r"/\*application:active_record\*/");
}

#[tokio::test]
async fn query_logs__test_empty_comments_are_not_added() {
    let cx = Cx::new(FIXTURES).await;
    let db = cx.db();
    db.set_query_logs(logs().tag(Tag::call(EMPTY, || None)));
    let (_, sql) = capture(raw::execute("select id from posts").run().on(db)).await;
    matched("L181", &sql, r"select id from posts$");
}

#[tokio::test]
async fn query_logs__test_sql_commenter_format() {
    let cx = Cx::isolated(FIXTURES).await;
    let db = cx.db();
    db.set_query_logs(logs().format(TagFormat::SqlCommenter).tag(Tag::Application));
    let (_, sql) = capture(Dashboard::query().first().on(db)).await;
    matched("L190", &sql, r"/\*application='active_record'\*/");
}

#[tokio::test]
async fn query_logs__test_custom_basic_tags() {
    let cx = Cx::isolated(FIXTURES).await;
    let db = cx.db();
    db.set_query_logs(
        logs()
            .tag(Tag::Application)
            .tag(Tag::fixed(CUSTOM_STRING, "test content")),
    );
    let (_, sql) = capture(Dashboard::query().first().on(db)).await;
    matched(
        "L198",
        &sql,
        r"/\*application:active_record,custom_string:test content\*/",
    );
}

#[tokio::test]
async fn query_logs__test_custom_proc_tags() {
    let cx = Cx::isolated(FIXTURES).await;
    let db = cx.db();
    db.set_query_logs(
        logs()
            .tag(Tag::Application)
            .tag(Tag::call(CUSTOM_PROC, || Some("test content".into()))),
    );
    let (_, sql) = capture(Dashboard::query().first().on(db)).await;
    matched(
        "L206",
        &sql,
        r"/\*application:active_record,custom_proc:test content\*/",
    );
}

#[tokio::test]
async fn query_logs__test_multiple_custom_tags() {
    let cx = Cx::isolated(FIXTURES).await;
    let db = cx.db();
    db.set_query_logs(
        logs()
            .tag(Tag::Application)
            .tag(Tag::call(CUSTOM_PROC, || Some("test content".into())))
            .tag(Tag::call(ANOTHER_PROC, || Some("more test content".into()))),
    );
    let (_, sql) = capture(Dashboard::query().first().on(db)).await;
    matched(
        "L217",
        &sql,
        r"/\*another_proc:more test content,application:active_record,custom_proc:test content\*/",
    );
}

#[tokio::test]
async fn query_logs__test_sqlcommenter_format_value() {
    let cx = Cx::isolated(FIXTURES).await;
    let db = cx.db();
    db.set_query_logs(
        logs()
            .format(TagFormat::SqlCommenter)
            .tag(Tag::Application)
            .tag(Tag::fixed(
                TRACESTATE,
                "congo=t61rcWkgMzE,rojo=00f067aa0ba902b7",
            ))
            .tag(Tag::call(CUSTOM_PROC, || Some("Joe's Shack".into()))),
    );
    let (_, sql) = capture(Dashboard::query().first().on(db)).await;
    matched(
        "L230",
        &sql,
        r"custom_proc='Joe%27s%20Shack',tracestate='congo%3Dt61rcWkgMzE%2Crojo%3D00f067aa0ba902b7'\*/",
    );
}

#[tokio::test]
async fn query_logs__test_sqlcommenter_format_allows_string_keys() {
    let cx = Cx::isolated(FIXTURES).await;
    let db = cx.db();
    // `"string" => "value"` is a tag like any other: names are typed, not symbols or strings.
    db.set_query_logs(
        logs()
            .format(TagFormat::SqlCommenter)
            .tag(Tag::Application)
            .tag(Tag::fixed(STRING, "value"))
            .tag(Tag::fixed(
                TRACESTATE,
                "congo=t61rcWkgMzE,rojo=00f067aa0ba902b7",
            ))
            .tag(Tag::call(CUSTOM_PROC, || Some("Joe's Shack".into()))),
    );
    let (_, sql) = capture(Dashboard::query().first().on(db)).await;
    matched(
        "L247",
        &sql,
        r"custom_proc='Joe%27s%20Shack',string='value',tracestate='congo%3Dt61rcWkgMzE%2Crojo%3D00f067aa0ba902b7'\*/",
    );
}

#[tokio::test]
async fn query_logs__test_sqlcommenter_format_value_string_coercible() {
    let cx = Cx::isolated(FIXTURES).await;
    let db = cx.db();
    db.set_query_logs(
        logs()
            .format(TagFormat::SqlCommenter)
            .tag(Tag::Application)
            .tag(Tag::call(CUSTOM_PROC, || Some(TagValue::Int(1234)))),
    );
    let (_, sql) = capture(Dashboard::query().first().on(db)).await;
    matched("L260", &sql, r"custom_proc='1234'\*/");
}

const SAME_CONNECTION: TagName = TagName::new("same_connection");
const FAKE_CONNECTION: TagName = TagName::new("fake_connection");

#[tokio::test]
async fn query_logs__test_connection_is_passed_to_tagging_proc() {
    let cx = Cx::isolated(FIXTURES).await;
    let connection = cx.db().acquire().await.unwrap();
    let id = connection.id();
    cx.db().set_query_logs(
        logs().tag(Tag::from_context(SAME_CONNECTION, move |context| {
            Some(TagValue::Bool(context.connection() == Some(id)))
        })),
    );
    let (_, sql) = capture(raw::execute("SELECT 1").run().on(&connection)).await;
    matched("L164", &sql, r"^SELECT 1 /\*same_connection:true\*/$");
}

#[tokio::test]
async fn query_logs__test_connection_does_not_override_already_existing_connection_in_context() {
    let cx = Cx::isolated(FIXTURES).await;
    // `Object.new`: a connection of another pool, so its id is not the executing one's.
    let elsewhere = loco_orm::Db::connect("sqlite::memory:").await.unwrap();
    let other = elsewhere.acquire().await.unwrap();
    let fake = other.id();
    let connection = cx
        .db()
        .with_query_context(QueryContext::new().with_connection(fake))
        .acquire()
        .await
        .unwrap();
    cx.db().set_query_logs(
        logs().tag(Tag::from_context(FAKE_CONNECTION, move |context| {
            Some(TagValue::Bool(context.connection() == Some(fake)))
        })),
    );
    let (_, sql) = capture(raw::execute("SELECT 1").run().on(&connection)).await;
    matched("L174", &sql, r"^SELECT 1 /\*fake_connection:true\*/$");
}

#[tokio::test]
async fn query_logs__test_custom_proc_context_tags() {
    let cx = Cx::isolated(FIXTURES).await;
    cx.db().set_query_logs(
        logs()
            .tag(Tag::Application)
            .tag(Tag::from_context(CUSTOM_CONTEXT_PROC, |context| {
                context.get(FOO).cloned()
            })),
    );
    let db = cx
        .db()
        .with_query_context(QueryContext::new().with(FOO, "bar"));
    let (_, sql) = capture(Dashboard::query().first().on(&db)).await;
    matched(
        "L279",
        &sql,
        r"/\*application:active_record,custom_context_proc:bar\*/",
    );
}
