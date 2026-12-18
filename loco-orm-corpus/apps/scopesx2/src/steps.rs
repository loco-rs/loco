//! Workload steps. Each returns the JSON `value` the SPEC defines.

use std::future::Future;
use std::pin::Pin;

use loco_orm::prelude::*;
use loco_orm::Clause;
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
];

async fn titles(q: Query<Post>, db: &Db) -> Vec<String> {
    q.select(Post::title).all(db).await.unwrap()
}

/// X01 the default order.
async fn x01(db: &Db) -> Value {
    json!({
        "all": titles(Post::query(), db).await,
        "unscoped": titles(Post::unscoped().order(Post::id), db).await,
        "reorder": titles(Post::query().reorder(Post::price.desc()), db).await,
        "reverse": titles(Post::query().reverse_order(), db).await,
    })
}

/// X02 scopes with default arguments.
async fn x02(db: &Db) -> Value {
    json!({
        "recent": titles(Post::query().recent(None), db).await,
        "recent1": titles(Post::query().recent(Some(1)), db).await,
        "cheap": titles(Post::query().cheap(None), db).await,
        "cheap5": titles(Post::query().cheap(Some(5)), db).await,
    })
}

/// X03 a scope returning nil is `all`.
async fn x03(db: &Db) -> Value {
    json!({
        "nil": titles(Post::query().by_status(None), db).await,
        "draft": titles(Post::query().by_status(Some("draft")), db).await,
    })
}

/// X04 chaining through an association.
async fn x04(db: &Db) -> Value {
    let ann = Author::find(1, db).await.unwrap();
    let bob = Author::find(2, db).await.unwrap();
    json!({
        "ann": titles(ann.related(Author::posts).published().cheap(None), db).await,
        "bob": titles(bob.related(Author::posts).published().recent(None), db).await,
        "ann_all": titles(ann.related(Author::posts), db).await,
    })
}

/// X05 merge across a join, and a subquery on the scope.
async fn x05(db: &Db) -> Value {
    let names: Vec<String> = Author::query()
        .joins(Author::posts)
        .merge_joined(
            Post::query()
                .published()
                .cheap(Some(9))
                .unscope(Clause::Order),
        )
        .distinct()
        .order(Author::name)
        .select(Author::name)
        .all(db)
        .await
        .unwrap();
    let inner: Vec<String> = Author::query()
        .filter(
            Author::id.in_query(
                Post::query()
                    .published()
                    .cheap(Some(9))
                    .select(Post::author_id),
            ),
        )
        .order(Author::name)
        .select(Author::name)
        .all(db)
        .await
        .unwrap();
    json!({"joined": names, "subquery": inner})
}

/// X06 preloaded association order.
async fn x06(db: &Db) -> Value {
    let authors = Author::query()
        .includes(Author::posts)
        .order(Author::id)
        .all(db)
        .await
        .unwrap();
    let mut out = serde_json::Map::new();
    for a in authors {
        let t: Vec<String> = a.posts().iter().map(|p| p.title.clone()).collect();
        out.insert(a.name.clone(), json!(t));
    }
    Value::Object(out)
}
