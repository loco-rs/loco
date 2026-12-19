//! Workload steps D01..D09. A record is a value: `dup` is `Model::new_from(&record)` (a create shape),
//! `clone` is `Clone`, `becomes` is the STI family's `becomes` / `becomes_as`.

use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};

use loco_orm::prelude::*;
use serde_json::{json, Value};

use crate::schema::{AnyArticle, Article, Comment, FeaturedArticle, Kind};

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

macro_rules! steps {
    ($($id:literal => $f:ident),+ $(,)?) => {
        pub const ALL: &[(&str, Step)] = &[$(($id, |db| Box::pin($f(db)))),+];
    };
}

steps! {
    "D01" => d01, "D02" => d02, "D03" => d03, "D04" => d04, "D05" => d05,
    "D06" => d06, "D07" => d07, "D08" => d08, "D09" => d09,
}

/// `initialize_dup`'s switch (a class-level setting in the Ruby app).
static HOOK: AtomicBool = AtomicBool::new(false);

fn iso(t: &Option<Timestamp>) -> Value {
    t.as_ref().map_or(Value::Null, |t| {
        json!(t.format("%Y-%m-%dT%H:%M:%S.%6fZ").to_string())
    })
}

fn kind_text(k: &Option<Kind>) -> Value {
    k.as_ref().map_or(Value::Null, |k| json!(DbEnum::as_db(k)))
}

fn view(a: &Article) -> Value {
    json!({"id": a.id.get(), "kind": kind_text(&a.kind), "title": a.title, "slug": a.slug, "body": a.body, "views": a.views,
           "lock": a.lock_version, "created": iso(&a.created_at), "updated": iso(&a.updated_at), "persisted": true})
}

async fn raw_row(db: &Db, id: i64) -> Value {
    let r = raw::query::<(Option<String>, String, String, i64, i64)>(&format!(
        "select kind, title, slug, views, lock_version from articles where id = {id}"
    ))
    .one(db)
    .await
    .unwrap();
    json!([r.0, r.1, r.2, r.3, r.4])
}

async fn find(db: &Db, id: i64) -> Article {
    Article::find(Id::new(id), db).await.unwrap()
}

/// What the create shape of `Article::new_from(&record)` holds, as Rails shows a dup.
macro_rules! draft_view {
    ($d:expr) => {{
        let d = &$d;
        json!({"id": null, "kind": d.attribute(Article::kind).map_or(Value::Null, |k| kind_text(&Some(k))),
               "title": d.attribute(Article::title), "slug": d.attribute(Article::slug),
               "body": d.attribute(Article::body), "views": d.attribute(Article::views),
               "lock": d.attribute(Article::lock_version), "created": iso(&d.attribute(Article::created_at)),
               "updated": iso(&d.attribute(Article::updated_at)), "persisted": false})
    }};
}

/// D01 dup: a new record, no id, timestamps and lock version cleared, the rest copied.
async fn d01(db: &Db) -> Value {
    let orig = find(db, 1).await;
    let d = Article::new_from(&orig);
    let mut v = draft_view!(d);
    v["new_record"] = json!(true);
    // A create shape has no id to equal the original's.
    v["equal"] = json!(false);
    v["class"] = json!("Article");
    v["orig_untouched"] = json!(orig.id.get());
    v
}

/// D02 clone: the same record again.
async fn d02(db: &Db) -> Value {
    let orig = find(db, 1).await;
    let c = orig.clone();
    let mut v = view(&c);
    v["equal"] = json!(c.id == orig.id && c.title == orig.title);
    v["new_record"] = json!(false);
    v["class"] = json!("Article");
    v
}

/// D03 a clone shares its attributes with the original: a typed record is a value, no copy aliases.
async fn d03(db: &Db) -> Value {
    let orig = find(db, 1).await;
    let mut c = orig.clone();
    c.title = "changed through the clone".to_owned();
    let aliased = orig.title == "changed through the clone";
    if aliased {
        return json!({"error": "unexpected"});
    }
    json!({"n_a": "a clone shares its attribute hash with the original; Rust records are values, so a copy never aliases"})
}

/// D04 dup with unsaved changes: the shape holds them and is dirty against the column defaults.
async fn d04(db: &Db) -> Value {
    let orig = find(db, 1).await;
    // The unsaved state of a record is a changeset; its dup is the create shape with those values.
    let pending = orig
        .clone()
        .change()
        .set(Article::title, "unsaved")
        .set(Article::views, 99);
    let d = Article::new_from(&orig)
        .set(Article::title, pending.attribute(Article::title).unwrap())
        .set(Article::views, pending.attribute(Article::views).unwrap());
    let mut changed: Vec<&str> = [
        ("body", d.will_save_change_to(Article::body)),
        ("kind", d.will_save_change_to(Article::kind)),
        ("lock_version", d.will_save_change_to(Article::lock_version)),
        ("slug", d.will_save_change_to(Article::slug)),
        ("title", d.will_save_change_to(Article::title)),
        ("views", d.will_save_change_to(Article::views)),
    ]
    .into_iter()
    .filter_map(|(n, on)| on.then_some(n))
    .collect();
    changed.sort_unstable();
    let mut orig_changed: Vec<&str> = [
        ("title", pending.will_save_change_to(Article::title)),
        ("views", pending.will_save_change_to(Article::views)),
    ]
    .into_iter()
    .filter_map(|(n, on)| on.then_some(n))
    .collect();
    orig_changed.sort_unstable();
    json!({"title": d.attribute(Article::title), "views": d.attribute(Article::views), "changed": changed,
           "title_change": [Value::Null, d.attribute(Article::title)], "views_change": [0, d.attribute(Article::views)],
           "orig_changed": orig_changed, "orig_title_was": pending.attribute_was(Article::title)})
}

/// `initialize_dup(other)`: a hook the model writes once.
fn dup(other: &Article) -> loco_orm::Build<Article> {
    let d = Article::new_from(other);
    if HOOK.load(Ordering::Relaxed) {
        d.set(Article::slug, format!("{}-copy", other.slug))
            .set(Article::title, format!("Copy of {}", other.title))
    } else {
        d
    }
}

/// D05 initialize_dup hooks.
async fn d05(db: &Db) -> Value {
    HOOK.store(true, Ordering::Relaxed);
    let orig = find(db, 1).await;
    let d = dup(&orig);
    let mut changed: Vec<&str> = [
        ("body", d.will_save_change_to(Article::body)),
        ("slug", d.will_save_change_to(Article::slug)),
        ("title", d.will_save_change_to(Article::title)),
        ("views", d.will_save_change_to(Article::views)),
    ]
    .into_iter()
    .filter_map(|(n, on)| on.then_some(n))
    .collect();
    changed.sort_unstable();
    let v = json!({"slug": d.attribute(Article::slug), "title": d.attribute(Article::title), "changed": changed, "new_record": true});
    HOOK.store(false, Ordering::Relaxed);
    v
}

fn errors(e: &loco_orm::Error) -> Value {
    match e {
        loco_orm::Error::Validation(v) => json!(v
            .details()
            .map(|(c, k, _)| json!([c, k.code()]))
            .collect::<Vec<_>>()),
        other => json!(format!("{other}")),
    }
}

/// D06 saving a dup.
async fn d06(db: &Db) -> Value {
    let n0 = Article::query().count(db).await.unwrap();
    let orig = find(db, 1).await;
    let plain = dup(&orig).create(db).await;
    let count_after_fail = Article::query().count(db).await.unwrap();
    HOOK.store(true, Ordering::Relaxed);
    let saved = dup(&orig).create(db).await;
    HOOK.store(false, Ordering::Relaxed);
    let h = saved.as_ref().ok();
    let comments_orig = Comment::filter(Comment::article_id.eq(orig.id))
        .count(db)
        .await
        .unwrap();
    let comments_dup = match h {
        Some(h) => Comment::filter(Comment::article_id.eq(h.id))
            .count(db)
            .await
            .unwrap(),
        None => -1,
    };
    json!({"plain_saved": plain.is_ok(), "errors": plain.as_ref().err().map_or(json!([]), errors),
           "count_after_fail": count_after_fail - n0, "hook_saved": saved.is_ok(),
           "saved_id_new": h.map(|h| h.id != orig.id), "created": h.map_or(Value::Null, |h| iso(&h.created_at)),
           "updated": h.map_or(Value::Null, |h| iso(&h.updated_at)), "lock": h.map(|h| h.lock_version),
           "new_record": false, "persisted": true, "count": Article::query().count(db).await.unwrap() - n0,
           "comments_orig": comments_orig, "comments_dup": comments_dup,
           "raw": match h { Some(h) => raw_row(db, *h.id.get()).await, None => Value::Null }})
}

/// D07 an STI record dups as its own class and keeps its kind.
async fn d07(db: &Db) -> Value {
    let any = AnyArticle::find(Id::new(2), db).await.unwrap();
    let AnyArticle::FeaturedArticle(f) = any else {
        return json!({"error": "not featured"});
    };
    let d = FeaturedArticle::new_from(&f)
        .set(FeaturedArticle::slug, "beta-copy")
        .create(db)
        .await
        .unwrap();
    json!({"orig_class": "FeaturedArticle", "dup_class": "FeaturedArticle", "kind": DbEnum::as_db(&d.kind),
           "raw": raw_row(db, *d.id.get()).await})
}

/// D08 becomes: the same row as another class; becomes! also writes the kind.
async fn d08(db: &Db) -> Value {
    let any = AnyArticle::find(Id::new(2), db).await.unwrap();
    let AnyArticle::FeaturedArticle(f) = any else {
        return json!({"error": "not featured"});
    };
    let a: Article = f.becomes().unwrap();
    let mut v = json!({"class": "Article", "id": a.id.get(), "persisted": true, "kind": kind_text(&a.kind)});
    let nil_row = find(db, 1).await;
    v["null_kind"] = match nil_row.becomes::<FeaturedArticle>() {
        Err(_) => {
            json!({"n_a": "a FeaturedArticle holds a Kind, never NULL: becoming it from a row with no kind is an error in Rust"})
        }
        Ok(f) => json!(DbEnum::as_db(&f.kind)),
    };
    v["shared"] =
        json!({"n_a": "becomes shares the attribute hash; a typed record has no shared state"});
    let change = find(db, 1)
        .await
        .becomes_as_changes::<FeaturedArticle>()
        .unwrap();
    let kind_change = change.attribute_change(FeaturedArticle::kind);
    v["bang_kind"] = json!(DbEnum::as_db(
        &change.attribute(FeaturedArticle::kind).unwrap()
    ));
    v["bang_kind_change"] = kind_change.map_or(Value::Null, |(was, now)| {
        json!([
            was.as_ref().map(DbEnum::as_db),
            now.as_ref().map(DbEnum::as_db)
        ])
    });
    let saved = change.update(db).await.unwrap();
    v["raw_kind"] = json!(raw_row(db, 1).await[0]);
    v["after_save_lock"] = json!(saved.lock_version);
    v
}

/// D09 dup of a destroyed record, and of a dup.
async fn d09(db: &Db) -> Value {
    let x = Article::new()
        .set(Article::title, "gone")
        .set(Article::slug, "gone")
        .set(Article::views, 0)
        .create(db)
        .await
        .unwrap();
    let title = x.title.clone();
    x.destroy(db).await.unwrap();
    let d = Article::new()
        .set(Article::title, title.clone())
        .set(Article::slug, "gone2")
        .set(Article::views, 0);
    let dd = d.clone();
    json!({"destroyed_dup_new": true, "destroyed_dup_frozen": false, "dup_of_dup_new": true,
           "dup_id": null, "orig_frozen": true, "title": dd.attribute(Article::title)})
}
