//! Polymorphicx3 steps Q01..Q06 (D2907).

use std::future::Future;
use std::pin::Pin;

use loco_orm::prelude::*;
use loco_orm::sql::*;
use serde_json::{json, Value};

use crate::schema::{Comment, HolderRecord, Page, Post, User};

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

macro_rules! steps {
    ($($id:literal => $f:ident),+ $(,)?) => {
        pub const ALL: &[(&str, Step)] = &[$(($id, |db| Box::pin($f(db)))),+];
    };
}

steps! { "Q01" => q01, "Q02" => q02, "Q03" => q03, "Q04" => q04, "Q05" => q05, "Q06" => q06 }

async fn stored(db: &Db) -> Value {
    let rows: Vec<(i64, String, i64, i64)> = loco_orm::raw::query::<(i64, String, i64, i64)>(
        "SELECT id, holder_kind, holder_ref, user_id FROM comments ORDER BY id",
    )
    .all(db)
    .await
    .unwrap();
    json!(rows)
}

/// Q01 `post.commenters`: users through the post's polymorphic comments (one per comment, repeats kept).
async fn q01(db: &Db) -> Value {
    let p = Post::find(Id::new(1), db).await.unwrap();
    let all: Vec<String> = p
        .related(Post::commenters)
        .order_by(User::id)
        .select(User::name)
        .all(db)
        .await
        .unwrap();
    let distinct: Vec<String> = p
        .related(Post::commenters)
        .distinct()
        .order_by(User::name)
        .select(User::name)
        .all(db)
        .await
        .unwrap();
    let count = p.related(Post::commenters).count(db).await.unwrap();
    json!({"all": all, "distinct": distinct, "count": count})
}

/// Q02 a preload of the through, and the stored type of a page comment.
async fn q02(db: &Db) -> Value {
    let posts = Post::query()
        .with(Post::commenters)
        .order_by(Post::id)
        .all(db)
        .await
        .unwrap();
    let per: Vec<usize> = posts.iter().map(|p| p.commenters().len()).collect();
    json!({"per_post": per, "stored": stored(db).await})
}

/// Q03 `joins(:commenters)` with a condition on the joined user, distinct and counted.
async fn q03(db: &Db) -> Value {
    let titles: Vec<String> = Post::query()
        .join(Post::commenters)
        .filter(User::name.eq("cy"))
        .order_by(Post::id)
        .select(Post::title)
        .all(db)
        .await
        .unwrap();
    let n = Post::query()
        .join(Post::commenters)
        .distinct()
        .count(db)
        .await
        .unwrap();
    json!({"titles": titles, "posts_with_commenters": n})
}

/// Q04 comments with a condition, the holder preloaded across types.
async fn q04(db: &Db) -> Value {
    let rows = Comment::query()
        .filter(Comment::body.ne("again"))
        .with(Comment::holder)
        .order_by(Comment::id)
        .all(db)
        .await
        .unwrap();
    let held: Vec<Value> = rows
        .iter()
        .map(|c| match c.holder() {
            HolderRecord::Post(p) => json!(["Post", p.title]),
            HolderRecord::Page(g) => json!(["Doc", g.title]),
        })
        .collect();
    json!(held)
}

/// Q05 `where(holder: [record, record])` with a mixed array and its negation.
async fn q05(db: &Db) -> Value {
    use crate::schema::Holder;
    let any = Comment::query()
        .filter(Comment::holder.any_of([Holder::Post(Id::new(2)), Holder::Page(Id::new(1))]))
        .order_by(Comment::id)
        .select(Comment::id)
        .all(db)
        .await
        .unwrap();
    let not = Comment::query()
        .filter(Comment::holder.any_of([Holder::Post(Id::new(1))]))
        .invert_where()
        .count(db)
        .await
        .unwrap();
    json!({"any": any.iter().map(|i: &Id<Comment>| i.into_inner()).collect::<Vec<_>>(), "not_post1": not})
}

/// Q06 `post.commenters << user`: the comment row is made with the holder's type and key.
async fn q06(db: &Db) -> Value {
    let p = Post::find(Id::new(2), db).await.unwrap();
    let u = User::find(Id::new(1), db).await.unwrap();
    let made = p
        .assoc(Post::commenters)
        .push(&u, db)
        .await
        .map(|_| "ok".to_string())
        .map_err(|e| e.label().to_string());
    let _ = Page::find(Id::new(1), db).await.unwrap();
    json!({"push": made.unwrap_or_else(|e| e), "stored": stored(db).await})
}
