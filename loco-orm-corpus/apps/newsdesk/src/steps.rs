//! Workload steps. Each returns the JSON `value` the SPEC defines.

use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use loco_orm::migrate::Collation;
use loco_orm::pg::{to_tsvector, websearch_to_tsquery, TsvectorOps, Weight};
use loco_orm::prelude::*;
use loco_orm::{sql, LikePattern, TxOptions};
use serde_json::{json, Value};
use tokio::sync::Barrier;

use crate::schema::{Archived, Byline, Desk, Story};

pub static PG: AtomicBool = AtomicBool::new(false);
pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

pub const ALL: &[(&str, Step)] = &[
    ("D01", |db| Box::pin(d01(db))),
    ("D02", |db| Box::pin(d02(db))),
    ("D03", |db| Box::pin(d03(db))),
    ("D04", |db| Box::pin(d04(db))),
    ("D05", |db| Box::pin(d05(db))),
    ("D06", |db| Box::pin(d06(db))),
    ("D07", |db| Box::pin(d07(db))),
    ("D08", |db| Box::pin(d08(db))),
    ("D09", |db| Box::pin(d09(db))),
    ("D10", |db| Box::pin(d10(db))),
];

fn pg() -> bool {
    PG.load(Ordering::Relaxed)
}

fn skipped() -> Value {
    json!({"skipped": "postgres-only"})
}

fn titles(rows: &[Story]) -> Vec<&str> {
    rows.iter().map(|s| s.title.as_str()).collect()
}

/// D01 collation-sensitive order (compared with ActiveRecord on the same dialect): the default
/// collation, then a forced binary order. Both end in the unique id.
async fn d01(_db: &Db) -> Value {
    let default = Story::query()
        .order(Story::title)
        .order(Story::id)
        .all()
        .await
        .unwrap();
    let binary = Story::query()
        .order(sql::collate(Story::title, Collation::Binary).asc())
        .order(Story::id)
        .all()
        .await
        .unwrap();
    json!({"default": titles(&default), "binary": titles(&binary)})
}

/// D02 case-insensitive order and match. SQLite: `NOCASE`; PostgreSQL has no such collation, so
/// `lower()` stands in (the same words in the same order, ties by id).
async fn d02(_db: &Db) -> Value {
    let (rows, matched) = if pg() {
        let rows = Story::query()
            .order(loco_orm::expr::lower(Story::title))
            .order(Story::id)
            .all()
            .await
            .unwrap();
        let n = Story::filter(loco_orm::expr::lower(Story::title).eq("apple prices"))
            .count()
            .await
            .unwrap();
        (rows, n)
    } else {
        let rows = Story::query()
            .order(sql::collate(Story::title, Collation::NoCase).asc())
            .order(Story::id)
            .all()
            .await
            .unwrap();
        let n = Story::filter(sql::collate(Story::title, Collation::NoCase).eq("apple prices"))
            .count()
            .await
            .unwrap();
        (rows, n)
    };
    json!({"order": titles(&rows), "matches": matched})
}

/// D03 generated columns: read, never written; they follow the source column.
async fn d03(_db: &Db) -> Value {
    let read = |s: &Story| json!([s.title_len, s.headline]);
    let before = Story::find(3).await.unwrap();
    let made = Story::new()
        .set(Story::desk_id, 4)
        .set(Story::slug, "gen-new")
        .set(Story::title, "Gén-new")
        .set(Story::body, "b")
        .set(Story::priority, 0)
        .create()
        .await
        .unwrap();
    let made = Story::find(made.id).await.unwrap();
    Story::filter(Story::id.eq(made.id))
        .change()
        .set(Story::title, "Gén-newer title")
        .update_all()
        .await
        .unwrap();
    let after = Story::find(made.id).await.unwrap();
    Story::filter(Story::id.eq(made.id))
        .delete_all()
        .await
        .unwrap();
    json!({"seed": read(&before), "created": read(&made), "updated": read(&after)})
}

async fn search(_db: &Db, q: &str) -> Value {
    if pg() {
        let doc = to_tsvector("english", Story::title)
            .set_weight(Weight::A)
            .concat_vector(to_tsvector("english", Story::body).set_weight(Weight::B));
        let query = websearch_to_tsquery("english", q);
        let rows: Vec<(i64, f64)> = Story::query()
            .filter(doc.clone().matches(query.clone()))
            .select((Story::id, doc.clone().rank(query.clone())))
            .order(doc.rank(query).desc())
            .order(Story::id)
            .all()
            .await
            .unwrap();
        json!(rows
            .into_iter()
            .map(|(i, r)| json!([i, format!("{r:.4}")]))
            .collect::<Vec<_>>())
    } else {
        let mut cond = Story::id.gt(0);
        for t in q.split_whitespace() {
            let pat = format!("%{t}%");
            cond = cond
                & (Story::title.ilike(LikePattern::new(pat.clone()).escape('\\'))
                    | Story::body.ilike(LikePattern::new(pat).escape('\\')));
        }
        let rows = Story::filter(cond).order(Story::id).all().await.unwrap();
        json!(rows.iter().map(|s| json!([s.id])).collect::<Vec<_>>())
    }
}

/// D04 full text over the generated tsvector (PostgreSQL ranked; SQLite `ilike` fallback by id).
async fn d04(db: &Db) -> Value {
    json!({"search": search(db, "search").await, "two": search(db, "database search").await,
           "none": search(db, "zeppelin").await})
}

fn label(e: Error) -> String {
    e.label().to_string()
}

/// D05 typed error classes: unique, foreign key, not null, check. Each leaves the tables as they were.
async fn d05(_db: &Db) -> Value {
    let unique = Story::new()
        .set(Story::desk_id, 1)
        .set(Story::slug, "eclair")
        .set(Story::title, "dup")
        .set(Story::body, "b")
        .set(Story::priority, 0)
        .create()
        .await
        .map(|_| "ok".to_string())
        .unwrap_or_else(label);
    let fk = Story::new()
        .set(Story::desk_id, 999)
        .set(Story::slug, "fk-orphan")
        .set(Story::title, "orphan")
        .set(Story::body, "b")
        .set(Story::priority, 0)
        .create()
        .await
        .map(|_| "ok".to_string())
        .unwrap_or_else(label);
    let not_null = raw::execute(
        "INSERT INTO stories (desk_id, slug, title, body, priority) VALUES (1, 'nn', NULL, 'b', 0)",
    )
    .run()
    .await
    .map(|_| "ok".to_string())
    .unwrap_or_else(label);
    let check = Story::new()
        .set(Story::desk_id, 1)
        .set(Story::slug, "chk")
        .set(Story::title, "bad priority")
        .set(Story::body, "b")
        .set(Story::priority, 10)
        .create()
        .await
        .map(|_| "ok".to_string())
        .unwrap_or_else(label);
    let n = Story::query().count().await.unwrap();
    json!({"unique": unique, "fk": fk, "not_null": not_null, "check": check, "stories": n})
}

/// D06 deadlock: two transactions lock two desks in opposite order. One is chosen as the victim
/// (`deadlock`), the other commits. PostgreSQL only (SQLite has no row locks).
async fn d06(db: &Db) -> Value {
    if !pg() {
        return skipped();
    }
    let gate = Barrier::new(2);
    let run = |first: i64, second: i64| {
        let gate = &gate;
        async move {
            db.transaction(async |tx| {
                Desk::filter(Desk::id.eq(first)).lock().one().on(tx).await?;
                gate.wait().await;
                Desk::filter(Desk::id.eq(second))
                    .lock()
                    .one()
                    .on(tx)
                    .await?;
                Ok::<_, Error>(())
            })
            .await
        }
    };
    let (a, b) = tokio::join!(run(1, 2), run(2, 1));
    let mut out: Vec<String> = [a, b]
        .into_iter()
        .map(|r| r.map(|()| "committed".to_string()).unwrap_or_else(label))
        .collect();
    out.sort();
    json!(out)
}

/// D07 statement timeout: `SET LOCAL statement_timeout` on the transaction, the slow statement
/// is cancelled (not retryable), the connection is usable afterwards. PostgreSQL only.
async fn d07(db: &Db) -> Value {
    if !pg() {
        return skipped();
    }
    let out: Result<(), Error> = db
        .transaction_with(
            TxOptions::new().statement_timeout(Duration::from_millis(150)),
            async |tx| {
                raw::execute("SELECT pg_sleep(3)").run().on(tx).await?;
                Ok(())
            },
        )
        .await;
    let (class, retryable) = match out {
        Ok(()) => ("ok".to_string(), false),
        Err(e) => {
            let r = e.is_retryable();
            (label(e), r)
        }
    };
    let after = Desk::query().count().await.unwrap();
    json!({"error": class, "retryable": retryable, "desks_after": after})
}

/// D08 schema-qualified tables (PostgreSQL): insert, read back, update and delete through models
/// whose table is `editorial.bylines` / `archive.stories`.
async fn d08(_db: &Db) -> Value {
    if !pg() {
        return skipped();
    }
    for (story, name) in [(1, "Ana"), (1, "Bo"), (4, "Cy")] {
        Byline::new()
            .set(Byline::story_id, story)
            .set(Byline::name, name)
            .create()
            .await
            .unwrap();
    }
    Byline::filter(Byline::name.eq("Bo"))
        .change()
        .set(Byline::name, "Bea")
        .update_all()
        .await
        .unwrap();
    let rows = Byline::query().order(Byline::id).all().await.unwrap();
    let names: Vec<_> = rows.iter().map(|b| json!([b.story_id, b.name])).collect();
    let for_one = Byline::filter(Byline::story_id.eq(1))
        .count()
        .await
        .unwrap();
    json!({"bylines": names, "story_1": for_one})
}

/// D09 multi-schema move: copy a story from `public.stories` to `archive.stories` and delete the
/// original in one transaction; a unique clash on the archive rolls the whole move back.
async fn d09(db: &Db) -> Value {
    if !pg() {
        return skipped();
    }
    let at = chrono::DateTime::from_timestamp(crate::r#gen::NOW_SECS, 0)
        .unwrap()
        .naive_utc();
    let mv = |id: i64| async move {
        db.transaction(async |_tx| {
            let s = Story::find(id).await?;
            Archived::new()
                .set(Archived::id, s.id)
                .set(Archived::slug, s.slug.clone())
                .set(Archived::title, s.title.clone())
                .set(Archived::archived_at, at)
                .create()
                .await?;
            Story::filter(Story::id.eq(id)).delete_all().await?;
            Ok::<_, Error>(())
        })
        .await
        .map(|()| "moved".to_string())
        .unwrap_or_else(label)
    };
    let first = mv(9).await;
    // 9 is gone from public: moving again is not_found, and the archive row stays single.
    let again = mv(9).await;
    let archived = Archived::query().order(Archived::id).all().await.unwrap();
    let left = Story::query().count().await.unwrap();
    json!({"first": first, "again": again,
           "archive": archived.iter().map(|a| json!([a.id, a.slug, a.title, a.archived_at.format("%Y-%m-%dT%H:%M:%S%.6fZ").to_string()])).collect::<Vec<_>>(),
           "public": left})
}

/// D10 generated column and constraints survive a bulk write: raise priorities per desk, read
/// `title_len` back grouped by desk.
async fn d10(_db: &Db) -> Value {
    Story::filter(Story::priority.lt(3))
        .change()
        .set(Story::priority, 3)
        .update_all()
        .await
        .unwrap();
    let rows: Vec<(i64, i64, Option<i64>)> = Story::query()
        .group(Story::desk_id)
        .order(Story::desk_id)
        .select((
            Story::desk_id,
            loco_orm::expr::count(),
            loco_orm::expr::sum(Story::title_len),
        ))
        .all()
        .await
        .unwrap();
    json!(rows
        .iter()
        .map(|(d, n, l)| json!([d, n, l]))
        .collect::<Vec<_>>())
}
