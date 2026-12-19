//! Workload steps C01..C09. Every step prints the counters after it.

use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::AtomicBool;

use loco_orm::prelude::*;
use serde_json::{json, Value};

use crate::schema::{Author, Comment, Post, PostTag, Tag};

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

/// True when the run is against PostgreSQL (kept for the harness; no step differs).
pub static PG: AtomicBool = AtomicBool::new(false);

macro_rules! steps {
    ($($id:literal => $f:ident),+ $(,)?) => {
        pub const ALL: &[(&str, Step)] = &[$(($id, |db| Box::pin(wrap($f(db), db)))),+];
    };
}

steps! {
    "C01" => c01, "C02" => c02, "C03" => c03, "C04" => c04, "C05" => c05,
    "C06" => c06, "C07" => c07, "C08" => c08, "C09" => c09, "C10" => c10, "C11" => c11,
}

fn seed_stamp() -> Timestamp {
    chrono::NaiveDateTime::parse_from_str("2026-02-01 00:00:00", "%Y-%m-%d %H:%M:%S")
        .unwrap()
        .and_utc()
}

/// The step's value plus the counters of every author and post: `[id, posts_count, bumped?, touched?]`
/// and `[id, author, likes, comments, post_tags, bumped?, touched?]`.
async fn wrap(step: impl Future<Output = Value>, db: &Db) -> Value {
    let value = step.await;
    let authors = Author::query().order(Author::id).all(db).await.unwrap();
    let posts = Post::query().order(Post::id).all(db).await.unwrap();
    json!({"result": value,
        "authors": authors.iter().map(|a| json!([*a.id.get(), a.posts_count, a.bumped_at.is_some(), a.updated_at != seed_stamp()])).collect::<Vec<_>>(),
        "posts": posts.iter().map(|p| json!([*p.id.get(), p.author_id.map(|a| *a.get()), p.likes_count, p.comments_count,
                                              p.post_tags_count, p.bumped_at.is_some(), p.updated_at != seed_stamp()])).collect::<Vec<_>>()})
}

fn p(n: i64) -> Id<Post> {
    Id::new(n)
}
fn a(n: i64) -> Id<Author> {
    Id::new(n)
}

/// C01 a nullable counter column: `update_counters` counts from NULL as zero.
async fn c01(db: &Db) -> Value {
    let n = Post::counters([p(1)])
        .add(Post::likes_count, 1)
        .update(db)
        .await
        .unwrap();
    let m = Post::counters([p(1)])
        .add(Post::likes_count, 2)
        .update(db)
        .await
        .unwrap();
    json!([n, m])
}

/// C02 `reset_counters(.., touch: true)`: the live count is written and `updated_at` moves.
async fn c02(db: &Db) -> Value {
    Post::counters([p(1)])
        .add(Post::comments_count, 40)
        .update(db)
        .await
        .unwrap();
    Post::counters([p(1)])
        .reset(Post::comments)
        .touch()
        .update(db)
        .await
        .unwrap();
    json!(null)
}

/// C03 `reset_counters` without touch leaves `updated_at`.
async fn c03(db: &Db) -> Value {
    Post::counters([p(2)])
        .add(Post::comments_count, 7)
        .update(db)
        .await
        .unwrap();
    Post::counters([p(2)])
        .reset(Post::comments)
        .update(db)
        .await
        .unwrap();
    json!(null)
}

/// C04 `update_counters(touch: [:updated_at, :bumped_at])`.
async fn c04(db: &Db) -> Value {
    let n = Post::counters([p(3)])
        .add(Post::comments_count, 1)
        .touch_columns((Post::updated_at, Post::bumped_at))
        .update(db)
        .await
        .unwrap();
    json!(n)
}

/// C05 `reset_counters(post, :tags)`: a has_many through resets the counter of its through association.
async fn c05(db: &Db) -> Value {
    Post::counters([p(1)])
        .add(Post::post_tags_count, 9)
        .update(db)
        .await
        .unwrap();
    Post::counters([p(1)])
        .reset(Post::tags)
        .update(db)
        .await
        .unwrap();
    json!(null)
}

/// C06 a post created for an author: the author counts it and `bumped_at` is the touch column.
async fn c06(db: &Db) -> Value {
    let post = Post::new()
        .set(Post::author_id, Some(a(2)))
        .set(Post::title, "P5")
        .create(db)
        .await
        .unwrap();
    json!(*post.id.get())
}

/// C07 a post moved: from one author to none, then to another.
async fn c07(db: &Db) -> Value {
    let post = Post::find(p(1), db).await.unwrap();
    let post = post
        .change()
        .set(Post::author_id, None)
        .update(db)
        .await
        .unwrap();
    post.change()
        .set(Post::author_id, Some(a(2)))
        .update(db)
        .await
        .unwrap();
    json!(null)
}

/// C08 the join model: creating and destroying `PostTag` moves `post_tags_count`.
async fn c08(db: &Db) -> Value {
    let made = PostTag::new()
        .set(PostTag::post_id, p(3))
        .set(PostTag::tag_id, Id::<Tag>::new(3))
        .create(db)
        .await
        .unwrap();
    let mid = Post::find(p(3), db).await.unwrap().post_tags_count;
    made.destroy(db).await.unwrap();
    json!(mid)
}

/// C09 a comment with no post counts nowhere; destroying a post's comment counts it down.
async fn c09(db: &Db) -> Value {
    Comment::new()
        .set(Comment::body, "orphan")
        .create(db)
        .await
        .unwrap();
    let c = Comment::find(Id::<Comment>::new(3), db).await.unwrap();
    c.destroy(db).await.unwrap();
    json!(null)
}

/// C10 an unowned post gets an owner: the author counts it and is touched.
async fn c10(db: &Db) -> Value {
    let post = Post::find(p(4), db).await.unwrap();
    post.change()
        .set(Post::author_id, Some(a(1)))
        .update(db)
        .await
        .unwrap();
    json!(null)
}

/// C11 `reset_counters` of the author's posts after a knock, with touch.
async fn c11(db: &Db) -> Value {
    Author::counters([a(1)])
        .add(Author::posts_count, 5)
        .update(db)
        .await
        .unwrap();
    Author::counters([a(1)])
        .reset(Author::posts)
        .touch()
        .update(db)
        .await
        .unwrap();
    json!(null)
}
