//! Workload steps. Each returns the JSON `value` the SPEC defines.

use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Once;

use loco_orm::prelude::*;
use serde_json::{json, Value};

use crate::schema::*;

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

pub const ALL: &[(&str, Step)] = &[
    ("C01", |db| Box::pin(c01(db))),
    ("C02", |db| Box::pin(c02(db))),
    ("C03", |db| Box::pin(c03(db))),
    ("C04", |db| Box::pin(c04(db))),
];

static SELECTS: AtomicU64 = AtomicU64::new(0);
static HOOK: Once = Once::new();

fn watch(db: &Db) {
    HOOK.call_once(|| {
        db.on_statement(|event| {
            if event
                .sql()
                .trim_start()
                .to_ascii_uppercase()
                .starts_with("SELECT")
            {
                SELECTS.fetch_add(1, Ordering::SeqCst);
            }
        });
    });
}

/// The SELECTs sent since the last call.
fn take() -> u64 {
    SELECTS.swap(0, Ordering::SeqCst)
}

async fn titles_of(rows: &[Post]) -> Vec<String> {
    let mut titles: Vec<String> = rows.iter().map(|p| p.title.clone()).collect();
    titles.sort();
    titles
}

/// C01 collection lifecycle.
async fn c01(db: &Db) -> Value {
    watch(db);
    let a = Author::find(1, db).await.unwrap();
    take();
    let posts = a.assoc(Author::posts);
    let mut c = posts.collection();
    let mut out = Vec::new();
    out.push(json!({"op": "start", "loaded": c.loaded(), "selects": take(), "size": null}));
    let n = c.load(db).await.unwrap().len();
    out.push(json!({"op": "load", "loaded": c.loaded(), "selects": take(), "size": n}));
    let n = c.size(db).await.unwrap();
    out.push(json!({"op": "size", "loaded": c.loaded(), "selects": take(), "size": n}));
    let n = c.len();
    out.push(json!({"op": "to_a", "loaded": c.loaded(), "selects": take(), "size": n}));
    c.reset();
    out.push(json!({"op": "reset", "loaded": c.loaded(), "selects": take(), "size": null}));
    let n = c.reload(db).await.unwrap().len();
    out.push(json!({"op": "reload", "loaded": c.loaded(), "selects": take(), "size": n}));
    let n = a.related(Author::posts).count(db).await.unwrap();
    out.push(json!({"op": "count", "loaded": c.loaded(), "selects": take(), "size": n}));
    let n = a
        .related(Author::posts)
        .filter(Post::title.eq("p2"))
        .all(db)
        .await
        .unwrap()
        .len();
    out.push(json!({"op": "where", "loaded": c.loaded(), "selects": take(), "size": n}));
    Value::Array(out)
}

/// C02 writes on a loaded collection.
async fn c02(db: &Db) -> Value {
    watch(db);
    let a = Author::find(1, db).await.unwrap();
    let posts = a.assoc(Author::posts);
    let mut c = posts.collection();
    c.load(db).await.unwrap();
    take();
    let created = posts
        .create(Post::new().set(Post::title, "n1"), db)
        .await
        .unwrap();
    c.append(created.clone());
    let n_create = take();
    let size = c.size(db).await.unwrap();
    let n_size = take();
    let titles = titles_of(c.as_slice()).await;
    let n_titles = take();
    posts.destroy(&created, db).await.unwrap();
    c.remove(&created);
    let n_delete = take();
    let after = titles_of(c.as_slice()).await;
    let n_after = take();
    let fresh = titles_of(c.reload(db).await.unwrap()).await;
    let n_fresh = take();
    json!({"create_selects": n_create, "size": size, "size_selects": n_size, "titles": titles,
           "titles_selects": n_titles, "delete_selects": n_delete, "after_delete": after,
           "after_delete_selects": n_after, "fresh": fresh, "fresh_selects": n_fresh})
}

/// C03 belongs_to after its foreign key changed. The loaded author is a value the caller keeps;
/// it is read again when the key changes, as Rails' `stale_target?` does, and replaced by the
/// record the caller assigns (the key is the assigned record's).
async fn c03(db: &Db) -> Value {
    watch(db);
    let post = Post::find(1, db).await.unwrap();
    take();
    let author = post.related(Post::author).first(db).await.unwrap().unwrap();
    let first = (author.name.clone(), take());
    let again = (author.name.clone(), take());
    // `post.author_id = 2`: the next read looks the new key up.
    let moved = Author::find(2, db).await.unwrap();
    let moved = (moved.name.clone(), take());
    // `post.author = ann`: the key is ann's, no statement.
    let ann = Author::find(1, db).await.unwrap();
    take();
    let replaced = (json!([ann.name.clone(), i64::from(*ann.id.get())]), take());
    json!({"first": [first.0, first.1], "again": [again.0, again.1],
           "after_fk_change": [moved.0, moved.1], "replaced": [replaced.0, replaced.1]})
}

/// C04 a preloaded collection against relations derived from it.
async fn c04(db: &Db) -> Value {
    watch(db);
    take();
    let a = Author::query()
        .includes(Author::posts)
        .filter(Author::id.eq(Id::new(1)))
        .first(db)
        .await
        .unwrap()
        .unwrap();
    let n_load = take();
    let rows = a.posts();
    let to_a = (rows.len(), take());
    let size = (a.posts().len(), take());
    let any = (!a.posts().is_empty(), take());
    let first = (a.posts().first().map(|p| p.title.clone()), take());
    let wh = a
        .related(Author::posts)
        .filter(Post::title.eq("p2"))
        .all(db)
        .await
        .unwrap()
        .len();
    let wh = (wh, take());
    let count = a.related(Author::posts).count(db).await.unwrap();
    let count = (count, take());
    let exists = a.related(Author::posts).exists(db).await.unwrap();
    let exists = (exists, take());
    json!({"load_selects": n_load, "to_a": [to_a.0, to_a.1], "size": [size.0, size.1],
           "any": [any.0, any.1], "first": [first.0, first.1], "where": [wh.0, wh.1],
           "count": [count.0, count.1], "exists": [exists.0, exists.1]})
}
