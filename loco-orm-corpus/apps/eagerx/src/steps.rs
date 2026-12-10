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
    ("X01", |db| Box::pin(x01(db))),
    ("X02", |db| Box::pin(x02(db))),
    ("X03", |db| Box::pin(x03(db))),
    ("X04", |db| Box::pin(x04(db))),
    ("X05", |db| Box::pin(x05(db))),
    ("X06", |db| Box::pin(x06(db))),
    ("X07", |db| Box::pin(x07(db))),
];

static QUERIES: AtomicU64 = AtomicU64::new(0);
static HOOK: Once = Once::new();

fn watch(db: &Db) {
    HOOK.call_once(|| {
        db.on_statement(|e| {
            if e.sql()
                .trim_start()
                .to_ascii_uppercase()
                .starts_with("SELECT")
            {
                QUERIES.fetch_add(1, Ordering::SeqCst);
            }
        });
    });
    QUERIES.store(0, Ordering::SeqCst);
}

fn out(v: Value) -> Value {
    json!({"v": v, "q": QUERIES.load(Ordering::SeqCst)})
}

macro_rules! shape {
    ($authors:expr, $rel:ident) => {{
        let authors = $authors;
        let v: Vec<Value> = authors
            .iter()
            .map(|a| {
                let mut titles: Vec<String> = a.$rel().iter().map(|p| p.title.clone()).collect();
                titles.sort();
                json!([a.name, titles])
            })
            .collect();
        v
    }};
}

async fn x01(db: &Db) -> Value {
    watch(db);
    let a = Author::query()
        .eager_load(Author::posts)
        .order_by(Author::id)
        .limit(2)
        .all(db)
        .await
        .unwrap();
    out(json!(shape!(a, posts)))
}

async fn x02(db: &Db) -> Value {
    watch(db);
    let a = Author::query()
        .eager_load(Author::posts)
        .order_by(Author::id)
        .limit(2)
        .offset(1)
        .all(db)
        .await
        .unwrap();
    out(json!(shape!(a, posts)))
}

async fn x03(db: &Db) -> Value {
    watch(db);
    let a = Author::query()
        .eager_load(Author::posts)
        .filter(Post::status.eq("draft"))
        .order_by(Author::id)
        .limit(2)
        .all(db)
        .await
        .unwrap();
    out(json!(shape!(a, posts)))
}

async fn x04(db: &Db) -> Value {
    watch(db);
    let a = Author::query()
        .eager_load(Author::posts)
        .order_by(Author::name.desc())
        .limit(2)
        .all(db)
        .await
        .unwrap();
    out(json!(shape!(a, posts)))
}

async fn x05(db: &Db) -> Value {
    watch(db);
    let a = Author::query()
        .eager_load(Author::published_posts)
        .order_by(Author::id)
        .limit(3)
        .all(db)
        .await
        .unwrap();
    out(json!(shape!(a, published_posts)))
}

async fn x06(db: &Db) -> Value {
    watch(db);
    let a = Author::query()
        .eager_load(Author::posts)
        .order_by(Author::id)
        .first(db)
        .await
        .unwrap()
        .unwrap();
    let mut titles: Vec<String> = a.posts().iter().map(|p| p.title.clone()).collect();
    titles.sort();
    out(json!([a.name, titles]))
}

/// X07 an order on the joined table under a limit: Rails adds the order columns to its distinct-ids select.
async fn x07(db: &Db) -> Value {
    watch(db);
    let r = Author::query()
        .eager_load(Author::posts)
        .order_by(Post::title)
        .limit(2)
        .all(db)
        .await;
    match r {
        Ok(a) => out(json!(shape!(a, posts))),
        Err(e) => out(json!({"error": e.label()})),
    }
}
