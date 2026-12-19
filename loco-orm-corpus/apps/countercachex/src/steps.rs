//! Workload steps. Each returns the JSON `value` the SPEC defines.

use std::future::Future;
use std::pin::Pin;

use loco_orm::prelude::*;
use serde_json::{json, Value};

use crate::schema::*;

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

pub const ALL: &[(&str, Step)] = &[
    ("M01", |db| Box::pin(m01(db))),
    ("M02", |db| Box::pin(m02(db))),
    ("M03", |db| Box::pin(m03(db))),
    ("M04", |db| Box::pin(m04(db))),
    ("M05", |db| Box::pin(m05(db))),
];

async fn counters(db: &Db) -> (Value, Value) {
    let posts: Vec<(Id<Post>, i32, i32)> = Post::query()
        .order(Post::id)
        .select((Post::id, Post::taggings_count, Post::tags_total))
        .all(db)
        .await
        .unwrap();
    let tags: Vec<(Id<Tag>, i32)> = Tag::query()
        .order(Tag::id)
        .select((Tag::id, Tag::uses))
        .all(db)
        .await
        .unwrap();
    (
        json!(posts
            .into_iter()
            .map(|(i, a, b)| json!([i64::from(*i.get()), a, b]))
            .collect::<Vec<_>>()),
        json!(tags
            .into_iter()
            .map(|(i, a)| json!([i64::from(*i.get()), a]))
            .collect::<Vec<_>>()),
    )
}

async fn snapshot(op: &str, db: &Db) -> Value {
    let (posts, tags) = counters(db).await;
    json!({"op": op, "posts": posts, "tags": tags})
}

/// M01 create taggings.
async fn m01(db: &Db) -> Value {
    let mut out = Vec::new();
    for (post, tag) in [(1, 1), (1, 2), (2, 1), (2, 3)] {
        Tagging::new()
            .set(Tagging::post_id, Id::new(post))
            .set(Tagging::tag_id, Id::new(tag))
            .create(db)
            .await
            .unwrap();
        out.push(snapshot(&format!("create {post}/{tag}"), db).await);
    }
    Value::Array(out)
}

/// M02 destroy, `delete` (no callbacks) and `delete_all`.
async fn m02(db: &Db) -> Value {
    let mut out = Vec::new();
    Tagging::find(1, db)
        .await
        .unwrap()
        .destroy(db)
        .await
        .unwrap();
    out.push(snapshot("destroy", db).await);
    // Rails `delete`: the row goes without its callbacks, so the counters stay.
    Tagging::filter(Tagging::id.eq(Id::new(2)))
        .delete_all(db)
        .await
        .unwrap();
    out.push(snapshot("delete", db).await);
    Tagging::filter(Tagging::post_id.eq(Id::new(2)))
        .delete_all(db)
        .await
        .unwrap();
    out.push(snapshot("delete_all", db).await);
    Value::Array(out)
}

/// M03 reassigning the belongs_to.
async fn m03(db: &Db) -> Value {
    let t = Tagging::new()
        .set(Tagging::post_id, Id::new(1))
        .set(Tagging::tag_id, Id::new(1))
        .create(db)
        .await
        .unwrap();
    let t = t
        .change()
        .set(Tagging::post_id, Id::new(2))
        .update(db)
        .await
        .unwrap();
    let after_post = snapshot("after_post", db).await;
    t.change()
        .set(Tagging::tag_id, Id::new(3))
        .update(db)
        .await
        .unwrap();
    let after_tag = snapshot("after_tag", db).await;
    let strip = |v: Value| json!({"posts": v["posts"], "tags": v["tags"]});
    json!({"after_post": strip(after_post), "after_tag": strip(after_tag)})
}

/// M04 corrupt then `reset_counters`.
async fn m04(db: &Db) -> Value {
    Post::counters([Id::new(1)])
        .add(Post::taggings_count, 98)
        .add(Post::tags_total, 99)
        .update(db)
        .await
        .unwrap();
    let c = counters(db).await;
    Tag::counters([Id::new(1)])
        .add(Tag::uses, 98)
        .update(db)
        .await
        .unwrap();
    let corrupted = {
        let (posts, tags) = counters(db).await;
        let _ = c;
        json!({"posts": posts, "tags": tags})
    };
    Post::counters([Id::new(1)])
        .reset(Post::taggings)
        .update(db)
        .await
        .unwrap();
    Tag::counters([Id::new(1)])
        .reset(Tag::taggings)
        .update(db)
        .await
        .unwrap();
    let (posts, tags) = counters(db).await;
    json!({"corrupted": corrupted, "after_reset": {"posts": posts, "tags": tags}})
}

/// M05 `update_counters`, `increment_counter`, `decrement_counter`.
async fn m05(db: &Db) -> Value {
    Post::counters([Id::new(1)])
        .add(Post::taggings_count, 5)
        .update(db)
        .await
        .unwrap();
    let (p, t) = counters(db).await;
    let after_update = json!({"posts": p, "tags": t});
    Post::counters([Id::new(2)])
        .add(Post::taggings_count, 1)
        .update(db)
        .await
        .unwrap();
    Post::counters([Id::new(2)])
        .add(Post::taggings_count, -3)
        .update(db)
        .await
        .unwrap();
    let (p, t) = counters(db).await;
    json!({"after_update": after_update, "after_inc_dec": {"posts": p, "tags": t}})
}
