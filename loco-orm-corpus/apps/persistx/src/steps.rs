//! Workload steps Q01..Q10: `save(validate: false)`, `update` vs `update!`, `update_attribute`,
//! `toggle!`, `increment!`/`decrement!` (with and without touch), `reload`, unchanged saves.
//! A record is a value: a save is `record.change()..update(db)`, `save(validate: false)` is
//! `.skip_validation()`, `increment!` is `update_counters`.

use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Once;

use loco_orm::prelude::*;
use loco_orm::raw;
use serde_json::{json, Value};

use crate::schema::{take_history, Post};

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

macro_rules! steps {
    ($($id:literal => $f:ident),+ $(,)?) => {
        pub const ALL: &[(&str, Step)] = &[$(($id, |db| Box::pin($f(db)))),+];
    };
}

steps! {
    "Q01" => q01, "Q02" => q02, "Q03" => q03, "Q04" => q04, "Q05" => q05,
    "Q06" => q06, "Q07" => q07, "Q08" => q08, "Q09" => q09, "Q10" => q10,
}

static STATEMENTS: AtomicUsize = AtomicUsize::new(0);
static HOOK: Once = Once::new();

/// Data statements sent while `run` runs (Rails: `sql.active_record` events that are not schema
/// or transaction statements).
async fn counted(db: &Db, run: impl AsyncFnOnce()) -> usize {
    HOOK.call_once(|| {
        db.on_statement(|e| {
            let sql = e.sql().trim_start().to_ascii_lowercase();
            if ["select", "insert", "update", "delete"]
                .iter()
                .any(|w| sql.starts_with(w))
            {
                STATEMENTS.fetch_add(1, Ordering::SeqCst);
            }
        });
    });
    let before = STATEMENTS.load(Ordering::SeqCst);
    run().await;
    STATEMENTS.load(Ordering::SeqCst) - before
}

fn iso(t: &Timestamp) -> String {
    t.format("%Y-%m-%dT%H:%M:%S.%6fZ").to_string()
}

fn view(p: &Post) -> Value {
    json!({"id": p.id.get(), "title": p.title, "published": p.published, "views": p.views, "score": p.score,
           "created": iso(&p.created_at), "updated": iso(&p.updated_at)})
}

async fn find(db: &Db, id: i64) -> Post {
    Post::find(id, db).await.unwrap()
}

async fn row(db: &Db, id: i64) -> Value {
    view(&find(db, id).await)
}

async fn external(db: &Db, sql: &str) {
    raw::execute(sql).run(db).await.unwrap();
}

fn errors(e: &Error) -> Value {
    json!(e
        .validation()
        .map(|v| v.full_messages())
        .unwrap_or_default())
}

/// Q01 save: validation on, a failure, `save(validate: false)`.
async fn q01(db: &Db) -> Value {
    let invalid = match find(db, 1)
        .await
        .change()
        .set(Post::title, "x")
        .update(db)
        .await
    {
        Ok(_) => json!({"saved": true}),
        Err(e) => json!({"saved": false, "errors": errors(&e), "history": take_history()}),
    };
    let bang = match find(db, 1)
        .await
        .change()
        .set(Post::title, "x")
        .update(db)
        .await
    {
        Ok(_) => json!("ok"),
        Err(e) => json!(e.label()),
    };
    let bang = json!({"result": bang, "history": take_history()});
    let saved = find(db, 1)
        .await
        .change()
        .set(Post::title, "x")
        .skip_validation()
        .update(db)
        .await
        .is_ok();
    let skipped = json!({"saved": saved, "history": take_history(), "row": row(db, 1).await});
    json!({"invalid": invalid, "bang": bang, "skipped": skipped})
}

/// Q02 update vs update!.
async fn q02(db: &Db) -> Value {
    let p = find(db, 1).await;
    let good = p
        .change()
        .set(Post::title, "ok title")
        .update(db)
        .await
        .is_ok();
    let good = json!({"saved": good, "history": take_history(), "row": row(db, 1).await});
    let blank = match p.change().set(Post::title, "").update(db).await {
        Ok(_) => json!({"saved": true}),
        Err(e) => {
            json!({"saved": false, "errors": errors(&e), "history": take_history(), "row": row(db, 1).await})
        }
    };
    let bang = match find(db, 1)
        .await
        .change()
        .set(Post::title, "")
        .update(db)
        .await
    {
        Ok(_) => json!("ok"),
        Err(e) => json!({"error": e.label(), "message": e.to_string()}),
    };
    let fine = find(db, 1)
        .await
        .change()
        .set(Post::title, "fine title")
        .update(db)
        .await
        .is_ok();
    json!({"good": good, "blank": blank, "bang": bang, "history": take_history(), "fine": fine, "row": row(db, 1).await})
}

/// Q03 update_attribute: validation skipped, callbacks run, every pending change written.
async fn q03(db: &Db) -> Value {
    external(db, "update posts set title = 'x' where id = 2").await;
    let one = find(db, 2)
        .await
        .change()
        .set(Post::published, false)
        .skip_validation()
        .update(db)
        .await
        .is_ok();
    let one = json!({"saved": one, "history": take_history(), "row": row(db, 2).await});
    let two = find(db, 2)
        .await
        .change()
        .set(Post::title, "yy")
        .set(Post::score, 11)
        .skip_validation()
        .update(db)
        .await
        .is_ok();
    let two = json!({"saved": two, "history": take_history(), "row": row(db, 2).await});
    json!({"one": one, "two": two})
}

/// Q04 toggle!.
async fn q04(db: &Db) -> Value {
    let p = find(db, 3).await;
    let on = p
        .change()
        .set(Post::published, !p.published)
        .skip_validation()
        .update(db)
        .await
        .unwrap();
    let a = json!({"published": on.published, "history": take_history(), "row": row(db, 3).await});
    let off = on
        .change()
        .set(Post::published, !on.published)
        .skip_validation()
        .update(db)
        .await
        .unwrap();
    let b = json!({"published": off.published, "history": take_history()});
    let q = find(db, 2).await;
    let inv = q
        .change()
        .set(Post::published, !q.published)
        .skip_validation()
        .update(db)
        .await
        .unwrap();
    json!({"on": a, "off": b,
           "invalid_row": {"published": inv.published, "history": take_history(), "row": row(db, 2).await}})
}

/// Q05 increment!/decrement! without touch: `update_counters`, no callbacks, `updated_at` unchanged.
async fn q05(db: &Db) -> Value {
    let mut steps = Vec::new();
    for (label, by) in [("inc", 1i64), ("inc5", 5), ("dec2", -2)] {
        Post::counters([Id::new(1)])
            .add(Post::views, by)
            .update(db)
            .await
            .unwrap();
        steps.push(json!({"label": label, "history": take_history(), "row": row(db, 1).await}));
    }
    Post::counters([Id::new(1)])
        .add(Post::score, 3)
        .update(db)
        .await
        .unwrap();
    steps.push(json!({"label": "score", "history": take_history(), "row": row(db, 1).await}));
    json!({"steps": steps, "memory": {"n_a": "a record is a value: increment! is update_counters, then the record is read again (Rails' memory equals the stored value)"}})
}

/// Q06 increment!/decrement! with touch.
async fn q06(db: &Db) -> Value {
    Post::counters([Id::new(3)])
        .add(Post::views, 1)
        .touch()
        .update(db)
        .await
        .unwrap();
    let one = json!({"history": take_history(), "row": row(db, 3).await});
    Post::counters([Id::new(1)])
        .add(Post::score, -1)
        .touch_columns(Post::created_at)
        .update(db)
        .await
        .unwrap();
    let two = json!({"history": take_history(), "row": row(db, 1).await});
    json!({"touch_true": one, "touch_column": two})
}

/// Q07 reload.
async fn q07(db: &Db) -> Value {
    let p = find(db, 1).await;
    external(
        db,
        "update posts set title = 'external', score = 77 where id = 1",
    )
    .await;
    let stale = p.title.clone();
    let fresh = p.reload(db).await.unwrap();
    let tmp = Post::new()
        .set(Post::title, "temp row")
        .create(db)
        .await
        .unwrap();
    take_history();
    external(
        db,
        &format!("delete from posts where id = {}", tmp.id.get()),
    )
    .await;
    let gone = match tmp.reload(db).await {
        Ok(_) => json!("ok"),
        Err(e) => json!(e.label()),
    };
    json!({"stale": stale, "reloaded": view(&fresh),
           "dirty_after_reload": {"n_a": "pending changes live in a changeset; reload answers a fresh record"},
           "deleted": gone})
}

/// Q08 save of an unchanged record sends no statement.
async fn q08(db: &Db) -> Value {
    let p = find(db, 1).await;
    take_history();
    let n = counted(db, async || {
        p.change().update(db).await.unwrap();
    })
    .await;
    let a = json!({"statements": n, "history": take_history(), "updated": iso(&p.updated_at)});
    let m = counted(db, async || {
        p.change()
            .set(Post::title, p.title.clone())
            .update(db)
            .await
            .unwrap();
    })
    .await;
    let b = json!({"statements": m, "history": take_history()});
    let k = counted(db, async || {
        p.change()
            .set(Post::title, p.title.clone())
            .skip_validation()
            .update(db)
            .await
            .unwrap();
    })
    .await;
    let c = json!({"statements": k, "history": take_history()});
    json!({"save": a, "same_value": b, "update_attribute": c})
}

/// Q09 changed and changed back; touch on an unchanged record.
async fn q09(db: &Db) -> Value {
    let p = find(db, 1).await;
    let changes = p
        .change()
        .set(Post::title, "temporary")
        .set(Post::title, p.title.clone());
    let changed = changes.has_changes_to_save();
    let n = counted(db, async || {
        changes.update(db).await.unwrap();
    })
    .await;
    let a = json!({"changed": changed, "statements": n, "history": take_history()});
    let t = find(db, 3).await;
    let m = counted(db, async || {
        t.touch(db).await.unwrap();
    })
    .await;
    let b = json!({"statements": m, "history": take_history(), "row": row(db, 3).await});
    json!({"reverted": a, "touch": b})
}

/// Q10 destroyed? / persisted? / previously_new_record? are types here.
async fn q10(_db: &Db) -> Value {
    json!({"n_a": "new, persisted and destroyed records are different types: a create shape has no id, a record is persisted, destroy consumes the record"})
}
