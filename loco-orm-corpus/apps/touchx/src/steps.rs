//! Workload steps. Each returns `{"result": .., "state": ..}`: the sites, pages and notes afterwards.

use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::AtomicBool;

use loco_orm::prelude::*;
use serde_json::{json, Value};

use crate::schema::{take_log, Note, Page, Site};

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

/// True when the run is against PostgreSQL (kept for the harness; no step differs).
pub static PG: AtomicBool = AtomicBool::new(false);

macro_rules! steps {
    ($($id:literal => $f:ident),+ $(,)?) => {
        pub const ALL: &[(&str, Step)] = &[$(($id, |db| Box::pin($f(db)))),+];
    };
}

steps! {
    "U01" => u01, "U02" => u02, "U03" => u03, "U04" => u04,
    "U05" => u05, "U06" => u06, "U07" => u07, "U08" => u08,
}

fn ts(t: Option<Timestamp>) -> Value {
    json!(t.map(|t| t.format("%Y-%m-%d %H:%M:%S").to_string()))
}

async fn state(db: &Db) -> Value {
    let sites = Site::query().order(Site::id).all(db).await.unwrap();
    let pages = Page::query().order(Page::id).all(db).await.unwrap();
    let notes = Note::query().order(Note::id).all(db).await.unwrap();
    json!({
        "sites": sites.iter().map(|s| json!([s.id.get(), s.pages_count, ts(Some(s.updated_at)), ts(s.touched_at)])).collect::<Vec<_>>(),
        "pages": pages.iter().map(|p| json!([p.id.get(), p.notes_count, ts(Some(p.updated_at)), ts(p.edited_at), ts(p.reviewed_at)])).collect::<Vec<_>>(),
        "notes": notes.iter().map(|n| json!([n.id.get(), n.page_id.get(), ts(Some(n.updated_at))])).collect::<Vec<_>>(),
    })
}

async fn done(db: &Db, result: Value) -> Value {
    json!({"result": result, "log": take_log(), "state": state(db).await})
}

/// U01 a note created: its page and the site touched, `notes_count` up.
async fn u01(db: &Db) -> Value {
    let n = Note::new()
        .set(Note::page_id, Id::from(2))
        .set(Note::body, "n2")
        .create(db)
        .await;
    done(db, json!(n.is_ok())).await
}

/// U02 a note destroyed: the counter down, both parents touched.
async fn u02(db: &Db) -> Value {
    let n = Note::find(1, db).await.unwrap();
    let r = n.destroy(db).await;
    done(db, json!(r.is_ok())).await
}

/// U03 `touch(:edited_at, :reviewed_at)`: both columns and `updated_at`, the site touched, its `after_commit` too.
async fn u03(db: &Db) -> Value {
    let p = Page::find(2, db).await.unwrap();
    let r = p
        .touch_columns((Page::edited_at, Page::reviewed_at), db)
        .await;
    done(db, json!(r.is_ok())).await
}

/// U04 a page created: the site's counter, the touch, the `after_commit` touching `touched_at`.
async fn u04(db: &Db) -> Value {
    let r = Page::new()
        .set(Page::site_id, Id::from(1))
        .set(Page::title, "p3")
        .set(Page::notes_count, 0)
        .create(db)
        .await;
    done(db, json!(r.is_ok())).await
}

/// U05 `no_touching` on pages: a note is created, the counter moves, nothing is touched.
async fn u05(db: &Db) -> Value {
    let guarded = db.no_touching::<Note>();
    let r = Note::new()
        .set(Note::page_id, Id::from(2))
        .set(Note::body, "quiet")
        .create(&guarded)
        .await;
    done(db, json!(r.is_ok())).await
}

/// U06 a page destroyed with its notes: counters, touches, the `after_commit`.
async fn u06(db: &Db) -> Value {
    let p = Page::find(2, db).await.unwrap();
    let r = p.destroy(db).await;
    done(db, json!(r.is_ok())).await
}

/// U07 a note moved to another page: both pages' counters and touches.
async fn u07(db: &Db) -> Value {
    let n = Note::new()
        .set(Note::page_id, Id::from(1))
        .set(Note::body, "mv")
        .create(db)
        .await
        .unwrap();
    take_log();
    let r = n.change().set(Note::page_id, Id::from(3)).update(db).await;
    done(db, json!(r.is_ok())).await
}

/// U08 `touch` on a note: the chain page, site; no counter moves.
async fn u08(db: &Db) -> Value {
    let n = Note::query()
        .order(Note::id)
        .first(db)
        .await
        .unwrap()
        .unwrap();
    let r = n.touch(db).await;
    done(db, json!(r.is_ok())).await
}
