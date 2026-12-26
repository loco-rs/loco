//! Querylogs steps QL01..QL15. Every step is portable; statements come from the statement hook.

use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::Mutex;

use loco_orm::prelude::*;
use loco_orm::query_logs::{QueryContext, QueryLogs, Tag, TagFormat, TagName, TagValue};
use serde_json::{json, Value};

use crate::schema::Note;

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

pub const ALL: &[(&str, Step)] = &[
    ("QL01", |db| Box::pin(ql01(db))),
    ("QL02", |db| Box::pin(ql02(db))),
    ("QL03", |db| Box::pin(ql03(db))),
    ("QL04", |db| Box::pin(ql04(db))),
    ("QL05", |db| Box::pin(ql05(db))),
    ("QL06", |db| Box::pin(ql06(db))),
    ("QL07", |db| Box::pin(ql07(db))),
    ("QL08", |db| Box::pin(ql08(db))),
    ("QL09", |db| Box::pin(ql09(db))),
    ("QL10", |db| Box::pin(ql10(db))),
    ("QL11", |db| Box::pin(ql11(db))),
    ("QL12", |db| Box::pin(ql12(db))),
    ("QL13", |db| Box::pin(ql13(db))),
    ("QL14", |db| Box::pin(ql14(db))),
    ("QL15", |db| Box::pin(ql15(db))),
    ("QL16", |db| Box::pin(ql16(db))),
];

static SQL: Mutex<Vec<String>> = Mutex::new(Vec::new());

pub fn install(db: &Db) {
    db.on_statement(|e| SQL.lock().unwrap().push(e.sql().to_owned()));
}

const REQUEST_ID: TagName = TagName::new("request_id");
const PID: TagName = TagName::new("pid");
const COUNTER: TagName = TagName::new("counter");
const NOTHING: TagName = TagName::new("nothing");

/// `$1` and `?` are the same placeholder; whitespace is one space.
fn norm(s: &str) -> String {
    let mut out = String::new();
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '$' && chars.peek().is_some_and(char::is_ascii_digit) {
            while chars.peek().is_some_and(char::is_ascii_digit) {
                chars.next();
            }
            out.push('?');
        } else {
            out.push(c);
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// What one statement tells about its comments: keyword, comments, where they sit.
fn describe(sql: &str) -> Option<Value> {
    let mut comments = Vec::new();
    let mut rest = sql;
    let mut first_comment_at = None;
    let mut offset = 0;
    while let Some(start) = rest.find("/*") {
        let Some(end) = rest[start..].find("*/") else {
            break;
        };
        comments.push(rest[start..start + end + 2].to_owned());
        first_comment_at.get_or_insert(offset + start);
        offset += start + end + 2;
        rest = &sql[offset..];
    }
    let stripped = {
        let mut s = sql.to_owned();
        for c in &comments {
            s = s.replacen(c, "", 1);
        }
        norm(&s)
    };
    let kind = stripped.split_whitespace().next()?.to_uppercase();
    let wanted = [
        "SELECT",
        "INSERT",
        "UPDATE",
        "DELETE",
        "BEGIN",
        "COMMIT",
        "ROLLBACK",
        "SAVEPOINT",
        "RELEASE",
    ];
    if !wanted.contains(&kind.as_str())
        || (!sql.contains("\"notes\"")
            && !["BEGIN", "COMMIT", "ROLLBACK", "SAVEPOINT", "RELEASE"].contains(&kind.as_str()))
    {
        return None;
    }
    let position = match first_comment_at {
        None => json!("none"),
        Some(0) => json!("prefix"),
        Some(at)
            if sql.trim_end().ends_with("*/")
                && at + comments.last().map_or(0, String::len) >= sql.trim_end().len() - 1 =>
        {
            json!("suffix")
        }
        Some(at) => {
            let before = norm(&sql[..at]);
            let after = norm(&sql[at + comments[0].len()..]);
            let tail = |s: &str, n: usize| {
                s.chars()
                    .rev()
                    .take(n)
                    .collect::<Vec<_>>()
                    .into_iter()
                    .rev()
                    .collect::<String>()
            };
            json!({"inner": [tail(&before, 24), after.chars().take(8).collect::<String>()]})
        }
    };
    Some(json!({"kind": kind, "comments": comments, "position": position}))
}

/// Rails wraps every save in BEGIN / COMMIT where a Loco single-statement write is autocommit, so transaction statements are
/// compared only where a step asks for them (QL08).
fn take_with(txn: bool) -> Value {
    let all: Vec<String> = std::mem::take(&mut *SQL.lock().unwrap());
    let txn_kinds = ["BEGIN", "COMMIT", "ROLLBACK", "SAVEPOINT", "RELEASE"];
    json!(all
        .iter()
        .filter_map(|s| describe(s))
        .filter(|d| txn || !txn_kinds.contains(&d["kind"].as_str().unwrap_or("")))
        .collect::<Vec<_>>())
}

fn take() -> Value {
    take_with(false)
}

/// Find, insert, update and delete one note on `h`.
async fn ops(h: &Db) {
    Note::find(Id::<Note>::new(1)).on(h).await.unwrap();
    let n = Note::new()
        .set(Note::body, "tmp")
        .create()
        .on(h)
        .await
        .unwrap();
    let n = n
        .change()
        .set(Note::body, "tmp2")
        .update()
        .on(h)
        .await
        .unwrap();
    n.destroy().on(h).await.unwrap();
}

async fn with(db: &Db, logs: QueryLogs, ctx: QueryContext) -> Value {
    with_ops(db, logs, ctx, false).await
}

/// `reads_only`: four finds instead of find / insert / update / delete (Rails evaluates a tag proc for the BEGIN and COMMIT
/// of each write too, which a counting proc would show).
async fn with_ops(db: &Db, logs: QueryLogs, ctx: QueryContext, reads_only: bool) -> Value {
    db.set_query_logs(logs);
    let h = db.with_query_context(ctx);
    take();
    if reads_only {
        for id in [1, 2, 3, 1] {
            Note::find(Id::<Note>::new(id)).on(&h).await.unwrap();
        }
    } else {
        ops(&h).await;
    }
    let out = take();
    db.clear_query_logs();
    out
}

/// QL01: the application tag.
async fn ql01(db: &Db) -> Value {
    with(
        db,
        QueryLogs::new().application("blog").tag(Tag::Application),
        QueryContext::new(),
    )
    .await
}

/// QL02: application, controller, action.
async fn ql02(db: &Db) -> Value {
    let logs = QueryLogs::new()
        .application("blog")
        .tag(Tag::Controller)
        .tag(Tag::Action)
        .tag(Tag::Application);
    with(db, logs, QueryContext::request("posts", "show")).await
}

/// QL03: prepend.
async fn ql03(db: &Db) -> Value {
    let logs = QueryLogs::new()
        .application("blog")
        .tag(Tag::Application)
        .prepend(true);
    with(db, logs, QueryContext::new()).await
}

/// QL04: sqlcommenter.
async fn ql04(db: &Db) -> Value {
    let logs = QueryLogs::new()
        .application("my blog/1")
        .tag(Tag::Application)
        .tag(Tag::Controller)
        .format(TagFormat::SqlCommenter);
    with(db, logs, QueryContext::request("posts", "show")).await
}

/// QL05: custom tags.
async fn ql05(db: &Db) -> Value {
    let logs = QueryLogs::new()
        .application("blog")
        .tag(Tag::Application)
        .tag(Tag::fixed(TagName::new("region"), "eu"))
        .tag(Tag::call(PID, || Some(TagValue::Int(4242))))
        .tag(Tag::context(REQUEST_ID))
        .tag(Tag::call(NOTHING, || None));
    with(
        db,
        logs,
        QueryContext::request("posts", "show").with(REQUEST_ID, "9f2"),
    )
    .await
}

/// QL06: a job context.
async fn ql06(db: &Db) -> Value {
    let logs = QueryLogs::new()
        .application("blog")
        .tag(Tag::Application)
        .tag(Tag::Job)
        .tag(Tag::Controller);
    with(db, logs, QueryContext::job("MailerJob")).await
}

/// QL07: cache_query_log_tags against a proc that counts.
async fn ql07(db: &Db) -> Value {
    static N: AtomicI64 = AtomicI64::new(0);
    let counting = |cache: bool| {
        N.store(0, Ordering::SeqCst);
        QueryLogs::new()
            .tag(Tag::call(COUNTER, || {
                Some(TagValue::Int(N.fetch_add(1, Ordering::SeqCst) + 1))
            }))
            .cache(cache)
    };
    let uncached = with_ops(db, counting(false), QueryContext::new(), true).await;
    let cached = with_ops(db, counting(true), QueryContext::new(), true).await;
    json!({"uncached": uncached, "cached": cached})
}

/// QL08: comments on transaction statements (BEGIN, SAVEPOINT, RELEASE). The closing COMMIT is QL16.
async fn ql08(db: &Db) -> Value {
    db.set_query_logs(QueryLogs::new().application("blog").tag(Tag::Application));
    take();
    let tx = db.begin().await.unwrap();
    Note::find(Id::<Note>::new(1)).on(&tx).await.unwrap();
    let sp = tx.savepoint("sp_1").await.unwrap();
    Note::find(Id::<Note>::new(2)).on(&sp).await.unwrap();
    sp.commit().await.unwrap();
    let out = take_with(true);
    tx.commit().await.unwrap();
    take();
    db.clear_query_logs();
    out
}

/// QL09: annotate.
async fn ql09(_db: &Db) -> Value {
    take();
    Note::filter(Note::id.eq(Id::<Note>::new(1)))
        .annotate("select note")
        .all()
        .await
        .unwrap();
    Note::filter(Note::id.eq(Id::<Note>::new(99)))
        .annotate("update note")
        .change()
        .set(Note::body, "x")
        .update_all()
        .await
        .unwrap();
    Note::filter(Note::id.eq(Id::<Note>::new(99)))
        .annotate("delete note")
        .delete_all()
        .await
        .unwrap();
    take()
}

/// QL10: annotate escaping and repeats.
async fn ql10(_db: &Db) -> Value {
    take();
    Note::query()
        .annotate("a */ b /* c")
        .filter(Note::id.eq(Id::<Note>::new(1)))
        .all()
        .await
        .unwrap();
    Note::query()
        .annotate("/* wrapped */")
        .annotate("second")
        .filter(Note::id.eq(Id::<Note>::new(1)))
        .all()
        .await
        .unwrap();
    Note::query()
        .annotate("same")
        .annotate("same")
        .filter(Note::id.eq(Id::<Note>::new(1)))
        .all()
        .await
        .unwrap();
    take()
}

/// QL11: optimizer hints.
async fn ql11(_db: &Db) -> Value {
    take();
    Note::query()
        .optimizer_hints("SeqScan(notes)")
        .filter(Note::id.eq(Id::<Note>::new(1)))
        .all()
        .await
        .unwrap();
    Note::query()
        .optimizer_hints("NoIndexScan(notes)")
        .annotate("both")
        .filter(Note::id.eq(Id::<Note>::new(1)))
        .all()
        .await
        .unwrap();
    take()
}

/// QL12: annotate with query logs.
async fn ql12(db: &Db) -> Value {
    db.set_query_logs(QueryLogs::new().application("blog").tag(Tag::Application));
    take();
    Note::filter(Note::id.eq(Id::<Note>::new(1)))
        .annotate("anno")
        .all()
        .await
        .unwrap();
    let a = take();
    db.set_query_logs(
        QueryLogs::new()
            .application("blog")
            .tag(Tag::Application)
            .prepend(true),
    );
    Note::filter(Note::id.eq(Id::<Note>::new(1)))
        .annotate("anno")
        .all()
        .await
        .unwrap();
    let b = take();
    db.clear_query_logs();
    json!({"append": a, "prepend": b})
}

/// QL13: escaping inside tag values.
async fn ql13(db: &Db) -> Value {
    let logs = QueryLogs::new()
        .application("a */ b /* c")
        .tag(Tag::Application);
    with(db, logs, QueryContext::new()).await
}

/// QL14: no tag has a value.
async fn ql14(db: &Db) -> Value {
    let logs = QueryLogs::new()
        .tag(Tag::Controller)
        .tag(Tag::call(NOTHING, || None));
    with(db, logs, QueryContext::new()).await
}

/// QL16: the closing COMMIT carries the comment (Rails tags every statement of the transaction).
async fn ql16(db: &Db) -> Value {
    db.set_query_logs(QueryLogs::new().application("blog").tag(Tag::Application));
    take();
    let tx = db.begin().await.unwrap();
    Note::find(Id::<Note>::new(1)).on(&tx).await.unwrap();
    tx.commit().await.unwrap();
    let out = take_with(true);
    db.clear_query_logs();
    out
}

/// QL15: tallies.
async fn ql15(_db: &Db) -> Value {
    json!({"notes": Note::query().count().await.unwrap()})
}
