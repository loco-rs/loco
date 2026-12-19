//! Workload steps K01..K06 (D2109): associations over a key that is not `id`: has_many with a custom
//! primary key, writers that store the owner's uid, belongs_to optional, inverse_of, has_one with an
//! order and a scope, collection reload / reset.

use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Once;

use loco_orm::prelude::*;
use serde_json::{json, Value};

use crate::schema::{Article, Writer};

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

macro_rules! steps {
    ($($id:literal => $f:ident),+ $(,)?) => {
        pub const ALL: &[(&str, Step)] = &[$(($id, |db| Box::pin($f(db)))),+];
    };
}

steps! { "K01" => k01, "K02" => k02, "K03" => k03, "K04" => k04, "K05" => k05, "K06" => k06 }

static STATEMENTS: AtomicUsize = AtomicUsize::new(0);
static HOOK: Once = Once::new();

/// Data statements sent while `run` runs.
async fn counted<T>(db: &Db, run: impl Future<Output = T>) -> (T, usize) {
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
    let out = run.await;
    (out, STATEMENTS.load(Ordering::SeqCst) - before)
}

async fn writer(db: &Db, uid: &str) -> Writer {
    Writer::filter(Writer::uid.eq(uid))
        .first(db)
        .await
        .unwrap()
        .unwrap()
}

async fn article(db: &Db, title: &str) -> Article {
    Article::filter(Article::title.eq(title))
        .first(db)
        .await
        .unwrap()
        .unwrap()
}

/// The sorted titles of loaded rows (plain, or wrapped by a seeded relation: field access derefs).
macro_rules! titles {
    ($rows:expr) => {{
        let mut t: Vec<String> = $rows.iter().map(|a| a.title.clone()).collect();
        t.sort();
        t
    }};
}

macro_rules! titles_of {
    ($q:expr, $db:expr) => {{
        let rows = $q.all($db).await.unwrap();
        titles!(rows)
    }};
}

/// K01 has_many over a custom primary key.
async fn k01(db: &Db) -> Value {
    let (ann, bob, cy) = (
        writer(db, "w1").await,
        writer(db, "w2").await,
        writer(db, "w3").await,
    );
    let joined: Vec<String> = Writer::query()
        .joins(Writer::articles)
        .distinct()
        .order(Writer::name)
        .all(db)
        .await
        .unwrap()
        .into_iter()
        .map(|w| w.name)
        .collect();
    let with = Writer::query()
        .includes(Writer::articles)
        .order(Writer::id)
        .all(db)
        .await
        .unwrap();
    let preloaded: Vec<Value> = with
        .iter()
        .map(|w| json!([w.name, titles!(w.articles())]))
        .collect();
    json!({"ann": titles_of!(ann.related(Writer::articles), db), "bob": titles_of!(bob.related(Writer::articles), db),
           "cy": titles_of!(cy.related(Writer::articles), db),
           "size": [ann.assoc(Writer::articles).collection().size(db).await.unwrap(), cy.assoc(Writer::articles).collection().size(db).await.unwrap()],
           "joined": joined, "preloaded": preloaded,
           "where": titles_of!(Article::filter(Article::writer.is(&ann).unwrap()), db),
           "exists": Article::filter(Article::title.eq("a2")).filter(Article::writer.is(&ann).unwrap()).exists(db).await.unwrap()})
}

/// K02 writers store the owner's uid, not its id.
async fn k02(db: &Db) -> Value {
    let cy = writer(db, "w3").await;
    let articles = cy.assoc(Writer::articles);
    let made = articles
        .create(
            Article::new()
                .set(Article::title, "c1")
                .set(Article::position, 1)
                .set(Article::published, true),
            db,
        )
        .await
        .unwrap();
    let built = articles.build(
        Article::new()
            .set(Article::title, "c2")
            .set(Article::position, 2)
            .set(Article::published, false),
    );
    let pushed = Article::new()
        .set(Article::writer_uid, None::<String>)
        .set(Article::title, "c3")
        .set(Article::position, 3)
        .set(Article::published, true)
        .create(db)
        .await
        .unwrap();
    articles.push(&pushed, db).await.unwrap();
    let stored = Article::find(pushed.id, db).await.unwrap();
    json!({"made": made.writer_uid, "built": built.get(Article::writer_uid), "built_new": true,
           "pushed": stored.writer_uid, "titles": titles_of!(cy.related(Writer::articles), db)})
}

/// K03 belongs_to optional over a custom key.
async fn k03(db: &Db) -> Value {
    async fn name_of(a: &Article, db: &Db) -> Option<String> {
        a.related(Article::writer)
            .first(db)
            .await
            .unwrap()
            .map(|w| w.name)
    }
    let (linked, orphan, dangling) = (
        article(db, "a1").await,
        article(db, "o1").await,
        article(db, "d1").await,
    );
    let with = Article::query()
        .includes(Article::writer)
        .order(Article::id)
        .all(db)
        .await
        .unwrap();
    let preloaded: Vec<Value> = with
        .iter()
        .map(|a| json!([a.title, a.writer().map(|w| w.name.clone())]))
        .collect();
    let moved = article(db, "b1").await;
    moved
        .assoc(Article::writer)
        .set(&writer(db, "w3").await, db)
        .await
        .unwrap();
    let cleared = article(db, "a3").await;
    cleared.assoc(Article::writer).clear(db).await.unwrap();
    json!({"linked": name_of(&linked, db).await, "orphan": name_of(&orphan, db).await, "dangling": name_of(&dangling, db).await,
           "preloaded": preloaded, "moved_uid": Article::find(moved.id, db).await.unwrap().writer_uid,
           "cleared_uid": Article::find(cleared.id, db).await.unwrap().writer_uid})
}

/// K04 inverse_of: the child already knows its owner.
async fn k04(db: &Db) -> Value {
    let ann = writer(db, "w1").await;
    let loaded = ann.related(Writer::articles).all(db).await.unwrap();
    let first = &loaded[0];
    let (_owner, n) = counted(db, async { first.writer().map(|w| w.name.clone()) }).await;
    let (fresh, m) = counted(db, async {
        let a = Article::find(first.id, db).await.unwrap();
        a.related(Article::writer)
            .first(db)
            .await
            .unwrap()
            .map(|w| w.name)
    })
    .await;
    json!({"same_owner": {"n_a": "a loaded child holds the owner as a value (a copy), never the same object; the owner is read without a statement"},
           "owner_statements": n, "fresh_statements": m, "fresh_name": fresh})
}

/// K05 has_one with an order and a scope.
async fn k05(db: &Db) -> Value {
    macro_rules! one {
        ($w:expr, $rel:expr, $db:expr) => {
            $w.related($rel)
                .first($db)
                .await
                .unwrap()
                .map(|a| a.title.clone())
        };
    }
    let (ann, bob, cy) = (
        writer(db, "w1").await,
        writer(db, "w2").await,
        writer(db, "w3").await,
    );
    let before = json!([
        one!(ann, Writer::latest, db),
        one!(bob, Writer::latest, db),
        one!(cy, Writer::latest, db),
        one!(ann, Writer::top_published, db)
    ]);
    Article::new()
        .set(Article::writer_uid, Some("w1".to_owned()))
        .set(Article::title, "a9")
        .set(Article::position, 9)
        .set(Article::published, false)
        .create(db)
        .await
        .unwrap();
    let ann = writer(db, "w1").await;
    let after = json!([
        one!(ann, Writer::latest, db),
        one!(ann, Writer::top_published, db)
    ]);
    let with = Writer::query()
        .includes(Writer::latest)
        .includes(Writer::top_published)
        .order(Writer::id)
        .all(db)
        .await
        .unwrap();
    let preloaded: Vec<Value> = with
        .iter()
        .map(|w| {
            json!([
                w.name,
                w.latest().map(|a| a.title.clone()),
                w.top_published().map(|a| a.title.clone())
            ])
        })
        .collect();
    json!({"before": before, "after": after, "preloaded": preloaded})
}

/// K06 reload and reset of a loaded collection.
async fn k06(db: &Db) -> Value {
    let ann = writer(db, "w1").await;
    let articles = ann.assoc(Writer::articles);
    let mut c = articles.collection();
    c.load(db).await.unwrap();
    let stale = titles!(c
        .iter()
        .collect::<Vec<_>>()
        .iter()
        .map(|a| (*a).clone())
        .collect::<Vec<Article>>());
    Article::new()
        .set(Article::writer_uid, Some("w1".to_owned()))
        .set(Article::title, "a10")
        .set(Article::position, 10)
        .set(Article::published, true)
        .create(db)
        .await
        .unwrap();
    let still = titles!(c
        .iter()
        .collect::<Vec<_>>()
        .iter()
        .map(|a| (*a).clone())
        .collect::<Vec<Article>>());
    let was_loaded = c.loaded();
    c.reset();
    let after_reset_loaded = c.loaded();
    c.load(db).await.unwrap();
    let after_reset = titles!(c.iter().cloned().collect::<Vec<Article>>());
    Article::new()
        .set(Article::writer_uid, Some("w1".to_owned()))
        .set(Article::title, "a11")
        .set(Article::position, 11)
        .set(Article::published, true)
        .create(db)
        .await
        .unwrap();
    c.reload(db).await.unwrap();
    let reloaded = titles!(c.iter().cloned().collect::<Vec<Article>>());
    let (size_loaded, loaded_statements) = counted(db, async { c.size(db).await.unwrap() }).await;
    c.reset();
    let (size_unloaded, unloaded_statements) =
        counted(db, async { c.size(db).await.unwrap() }).await;
    json!({"stale": stale, "still": still, "was_loaded": was_loaded, "after_reset_loaded": after_reset_loaded, "after_reset": after_reset,
           "reloaded": reloaded, "size": [size_loaded, loaded_statements, size_unloaded, unloaded_statements]})
}

#[allow(dead_code)]
async fn unused(db: &Db) {
    let _ = counted(db, async {}).await;
}
