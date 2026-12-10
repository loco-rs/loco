//! Workload steps V01..V04 (D2112): two default scopes, merge of scopes that name the same column,
//! `unscoped` with a block (a value here), scopes over a has_many through.

use std::future::Future;
use std::pin::Pin;

use loco_orm::prelude::*;
use serde_json::{json, Value};

use crate::schema::{Author, Comment, Post};

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

macro_rules! steps {
    ($($id:literal => $f:ident),+ $(,)?) => {
        pub const ALL: &[(&str, Step)] = &[$(($id, |db| Box::pin($f(db)))),+];
    };
}

steps! { "V01" => v01, "V02" => v02, "V03" => v03, "V04" => v04 }

async fn titles(q: Query<Post>, db: &Db) -> Vec<String> {
    q.all(db)
        .await
        .unwrap()
        .into_iter()
        .map(|p| p.title)
        .collect()
}

async fn bodies<S, L>(q: Query<Comment, S, L>, db: &Db) -> Vec<String>
where
    L: loco_orm::load::LoadSet<Comment, Output = Comment>,
{
    let mut b: Vec<String> = q
        .all(db)
        .await
        .unwrap()
        .into_iter()
        .map(|c| c.body)
        .collect();
    b.sort();
    b
}

/// V01 two default scopes: both apply, in the order written.
async fn v01(db: &Db) -> Value {
    json!({"all": titles(Post::query(), db).await,
           "unscoped": titles(Post::unscoped().order_by(Post::id), db).await,
           "desc": titles(Post::query().order_by(Post::id.desc()), db).await,
           "reorder": titles(Post::query().reorder(Post::id.desc()), db).await,
           "unscope_where": titles(Post::query().unscope(Post::archived), db).await,
           "unscope_order": titles(Post::query().unscope(loco_orm::Clause::Order).order_by(Post::title), db).await,
           "count": Post::query().count(db).await.unwrap(),
           "unscoped_count": Post::unscoped().count(db).await.unwrap()})
}

/// V02 merge of scopes that name the same column: the merged one replaces.
async fn v02(db: &Db) -> Value {
    let draft = || Post::filter(Post::status.eq("draft"));
    let published = || Post::filter(Post::status.eq("published"));
    json!({"equality": titles(draft().merge(published()), db).await,
           "range": titles(Post::filter(Post::views.between(10, 30)).merge(Post::filter(Post::views.between(40, 50))), db).await,
           "other_column": titles(draft().merge(Post::filter(Post::views.between(15, 50))), db).await,
           "mixed": titles(Post::filter(Post::status.eq("draft") & Post::views.eq(15)).merge(published()), db).await,
           "not_equal": titles(draft().merge(Post::filter(Post::status.ne("draft"))), db).await,
           "in_list": titles(Post::filter(Post::status.in_list(["draft"])).merge(Post::filter(Post::status.in_list(["published", "draft"]))), db).await,
           "or": titles(Post::filter(Post::status.eq("draft") | Post::views.eq(5)), db).await,
           "reverse": titles(published().merge(draft()), db).await})
}

/// V03 `unscoped { .. }` is the query value `Post::unscoped()`; an association read inside the block is
/// `related_unscoped`.
async fn v03(db: &Db) -> Value {
    let ann = Author::find(Id::new(1), db).await.unwrap();
    let inside = json!([
        titles(
            Post::unscoped()
                .filter(Post::status.eq("published"))
                .order_by(Post::id),
            db
        )
        .await,
        titles(ann.related_unscoped(Author::posts).order_by(Post::id), db).await,
        Post::unscoped().count(db).await.unwrap(),
    ]);
    let outside = json!([
        titles(Post::filter(Post::status.eq("published")), db).await,
        titles(ann.related(Author::posts), db).await,
        Post::query().count(db).await.unwrap(),
    ]);
    let nested = titles(
        Post::unscoped()
            .filter(Post::author_id.eq(Id::new(1)))
            .order_by(Post::id),
        db,
    )
    .await;
    json!({"inside": inside, "outside": outside, "nested": nested,
           "after": titles(Post::filter(Post::author_id.eq(Id::new(1))), db).await})
}

/// V04 has_many through: the source's default scope applies, and a scope on the through.
async fn v04(db: &Db) -> Value {
    let ann = Author::find(Id::new(1), db).await.unwrap();
    let bob = Author::find(Id::new(2), db).await.unwrap();
    let joined: Vec<String> = Author::query()
        .join(Author::comments)
        .distinct()
        .order_by(Author::name)
        .all(db)
        .await
        .unwrap()
        .into_iter()
        .map(|a| a.name)
        .collect();
    let merged = bodies(
        Comment::query()
            .join(Comment::post)
            .merge_joined(Post::filter(Post::status.eq("published"))),
        db,
    )
    .await;
    json!({"ann": bodies(ann.related_through(Author::comments), db).await, "bob": bodies(bob.related_through(Author::comments), db).await,
           "ann_approved": bodies(ann.related_through(Author::approved_comments), db).await,
           "bob_approved": bodies(bob.related_through(Author::approved_comments), db).await,
           "filtered": bodies(ann.related_through(Author::comments).filter(Comment::approved.eq(true)), db).await,
           "count": [ann.related_through(Author::comments).count(db).await.unwrap(), bob.related_through(Author::comments).count(db).await.unwrap()],
           "joined": joined, "merged": merged})
}

#[allow(dead_code)]
async fn unused(db: &Db) {
    let _ = (Author::query(), bodies(Comment::query(), db).await);
}
