//! Joinsx steps J01..J18 (D1923): nested joins, left joins, string-style joins, association scopes inside
//! joins, merging an associated model's scope, distinct with joins, one table joined twice.
//! Rows come back as arrays, in an order the step fixes.

use std::future::Future;
use std::pin::Pin;

use loco_orm::prelude::*;
use loco_orm::sql::*;
use serde_json::{json, Value};

use crate::schema::{Author, Comment, Country, Post};

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

macro_rules! steps {
    ($($id:literal => $f:ident),+ $(,)?) => {
        pub const ALL: &[(&str, Step)] = &[$(($id, |db| Box::pin($f(db)))),+];
    };
}

steps! {
    "J01" => j01, "J02" => j02, "J03" => j03, "J04" => j04, "J05" => j05, "J06" => j06,
    "J07" => j07, "J08" => j08, "J09" => j09, "J10" => j10, "J11" => j11, "J12" => j12,
    "J13" => j13, "J14" => j14, "J15" => j15, "J16" => j16, "J17" => j17, "J18" => j18,
}

alias!(pub Commenter = Author as "commenters_comments");
alias!(pub PostAuthor = Author as "authors_posts");

fn n<M>(id: Id<M>) -> i64 {
    id.into_inner()
}

/// J01 nested joins: `Author.joins(posts: :comments)`.
async fn j01(db: &Db) -> Value {
    let rows: Vec<(Id<Author>, Id<Post>, Id<Comment>)> = Author::query()
        .join(Author::posts)
        .join(Post::comments)
        .order_by(Comment::id)
        .select((Author::id, Post::id, Comment::id))
        .all(db)
        .await
        .unwrap();
    json!(rows
        .into_iter()
        .map(|(a, p, c)| [n(a), n(p), n(c)])
        .collect::<Vec<_>>())
}

/// J02 two associations side by side: `Post.joins(:author, :comments)`.
async fn j02(db: &Db) -> Value {
    let rows: Vec<(Id<Post>, String, Id<Comment>)> = Post::query()
        .join(Post::author)
        .join(Post::comments)
        .order_by(Comment::id)
        .select((Post::id, Author::name, Comment::id))
        .all(db)
        .await
        .unwrap();
    json!(rows
        .into_iter()
        .map(|(p, a, c)| json!([n(p), a, n(c)]))
        .collect::<Vec<_>>())
}

/// J03 three levels, the last back to `authors`: `Author.joins(posts: { comments: :commenter })`.
async fn j03(db: &Db) -> Value {
    let rows: Vec<(Id<Author>, Id<Post>, Id<Comment>, String)> = Author::query()
        .join(Author::posts)
        .join(Post::comments)
        .join_alias::<Commenter, _, _>(Comment::commenter)
        .order_by(Comment::id)
        .select((
            Author::id,
            Post::id,
            Comment::id,
            Commenter::col(Author::name),
        ))
        .all(db)
        .await
        .unwrap();
    json!(rows
        .into_iter()
        .map(|(a, p, c, who)| json!([n(a), n(p), n(c), who]))
        .collect::<Vec<_>>())
}

/// J04 `left_joins` to find the missing: authors without posts, and (author, post) without comments.
async fn j04(db: &Db) -> Value {
    let none: Vec<Id<Author>> = Author::query()
        .left_join(Author::posts)
        .filter(Post::id.is_null())
        .order_by(Author::id)
        .select(Author::id)
        .all(db)
        .await
        .unwrap();
    let bare: Vec<(Id<Author>, Option<Id<Post>>)> = Author::query()
        .left_join(Author::posts)
        .left_join(Post::comments)
        .filter(Comment::id.is_null())
        .order_by((Author::id, Post::id))
        .select((Author::id, Post::id))
        .all(db)
        .await
        .unwrap();
    json!({
        "no_posts": none.into_iter().map(n).collect::<Vec<_>>(),
        "no_comments": bare.into_iter().map(|(a, p)| json!([n(a), p.map(n)])).collect::<Vec<_>>(),
    })
}

/// J05 a left join counted per group: zero stays.
async fn j05(db: &Db) -> Value {
    let rows: Vec<(Id<Author>, i64)> = Author::query()
        .left_join(Author::posts)
        .group_by(Author::id)
        .order_by(Author::id)
        .select((Author::id, count_of(Post::id)))
        .all(db)
        .await
        .unwrap();
    json!(rows.into_iter().map(|(a, c)| [n(a), c]).collect::<Vec<_>>())
}

/// J06 a join written as SQL: `joins("INNER JOIN authors ON authors.id = posts.author_id")`, and a left one
/// with a second condition in the ON clause.
async fn j06(db: &Db) -> Value {
    let inner: Vec<Id<Post>> = Post::query()
        .join_on::<Author, _, _>(Author::id.eq(Post::author_id))
        .filter(Author::name.eq("Ann"))
        .order_by(Post::id)
        .select(Post::id)
        .all(db)
        .await
        .unwrap();
    let left: Vec<(Id<Post>, Option<Id<Comment>>)> = Post::query()
        .left_join_on::<Comment, _, _>(Comment::post_id.eq(Post::id) & Comment::spam.eq(false))
        .order_by((Post::id, Comment::id))
        .select((Post::id, Comment::id))
        .all(db)
        .await
        .unwrap();
    json!({
        "inner": inner.into_iter().map(n).collect::<Vec<_>>(),
        "left": left.into_iter().map(|(p, c)| json!([n(p), c.map(n)])).collect::<Vec<_>>(),
    })
}

/// J07 an association join and a string join in one query.
async fn j07(db: &Db) -> Value {
    let rows: Vec<(Id<Post>, String)> = Post::query()
        .join(Post::comments)
        .join_on::<Author, _, _>(Author::id.eq(Comment::commenter_id))
        .order_by(Comment::id)
        .select((Post::id, Author::name))
        .all(db)
        .await
        .unwrap();
    json!(rows
        .into_iter()
        .map(|(p, a)| json!([n(p), a]))
        .collect::<Vec<_>>())
}

/// J08 an association's own scope goes into the join: `joins(:visible_comments)`, and left.
async fn j08(db: &Db) -> Value {
    let inner: Vec<(Id<Post>, Id<Comment>)> = Post::query()
        .join(Post::visible_comments)
        .order_by(Comment::id)
        .select((Post::id, Comment::id))
        .all(db)
        .await
        .unwrap();
    let missing: Vec<Id<Post>> = Post::query()
        .left_join(Post::visible_comments)
        .filter(Comment::id.is_null())
        .order_by(Post::id)
        .select(Post::id)
        .all(db)
        .await
        .unwrap();
    json!({
        "inner": inner.into_iter().map(|(p, c)| [n(p), n(c)]).collect::<Vec<_>>(),
        "without_visible": missing.into_iter().map(n).collect::<Vec<_>>(),
    })
}

/// J09 the scope below a nested join: `Author.joins(posts: :visible_comments)`.
async fn j09(db: &Db) -> Value {
    let rows: Vec<(Id<Author>, Id<Comment>)> = Author::query()
        .join(Author::posts)
        .join(Post::visible_comments)
        .order_by(Comment::id)
        .select((Author::id, Comment::id))
        .all(db)
        .await
        .unwrap();
    json!(rows
        .into_iter()
        .map(|(a, c)| [n(a), n(c)])
        .collect::<Vec<_>>())
}

/// J10 `Post.joins(:comments).merge(Comment.spammy)`.
async fn j10(db: &Db) -> Value {
    let rows: Vec<(Id<Post>, Id<Comment>)> = Post::query()
        .join(Post::comments)
        .merge_joined(Comment::spammy())
        .order_by(Comment::id)
        .select((Post::id, Comment::id))
        .all(db)
        .await
        .unwrap();
    json!(rows
        .into_iter()
        .map(|(p, c)| [n(p), n(c)])
        .collect::<Vec<_>>())
}

/// J11 the same merge on a left join: the WHERE makes it an inner join.
async fn j11(db: &Db) -> Value {
    let rows: Vec<Id<Post>> = Post::query()
        .left_join(Post::comments)
        .merge_joined(Comment::spammy())
        .order_by(Post::id)
        .select(Post::id)
        .all(db)
        .await
        .unwrap();
    json!(rows.into_iter().map(n).collect::<Vec<_>>())
}

/// J12 `distinct` with joins, and what `count` says about it.
async fn j12(db: &Db) -> Value {
    let q = || Post::query().join(Post::comments);
    let ids: Vec<Id<Post>> = q()
        .distinct()
        .order_by(Post::id)
        .select(Post::id)
        .all(db)
        .await
        .unwrap();
    json!({
        "ids": ids.into_iter().map(n).collect::<Vec<_>>(),
        "rows": q().count(db).await.unwrap(),
        "distinct": q().distinct().count(db).await.unwrap(),
    })
}

/// J13 `distinct` with an order on a joined column.
async fn j13(db: &Db) -> Value {
    let names: Vec<String> = Post::query()
        .join(Post::author)
        .distinct()
        .order_by(Author::name)
        .select(Author::name)
        .all(db)
        .await
        .unwrap();
    json!(names)
}

/// J14 one table twice: the commenter and the post's author, each filtered.
async fn j14(db: &Db) -> Value {
    let ids: Vec<Id<Comment>> = Comment::query()
        .join(Comment::commenter)
        .join(Comment::post)
        .join_alias::<PostAuthor, _, _>(Post::author)
        .filter(Author::name.eq("Bob") & PostAuthor::col(Author::name).eq("Ann"))
        .order_by(Comment::id)
        .select(Comment::id)
        .all(db)
        .await
        .unwrap();
    json!(ids.into_iter().map(n).collect::<Vec<_>>())
}

/// J15 the two aliases compared: comments by the author of their own post.
async fn j15(db: &Db) -> Value {
    let ids: Vec<Id<Comment>> = Comment::query()
        .join(Comment::commenter)
        .join(Comment::post)
        .join_alias::<PostAuthor, _, _>(Post::author)
        .filter(Author::id.eq(PostAuthor::col(Author::id)))
        .order_by(Comment::id)
        .select(Comment::id)
        .all(db)
        .await
        .unwrap();
    json!(ids.into_iter().map(n).collect::<Vec<_>>())
}

/// J16 where on the joined table, order and limit.
async fn j16(db: &Db) -> Value {
    let ids: Vec<Id<Post>> = Post::query()
        .join(Post::author)
        .filter(Author::country_id.eq(Id::<Country>::from(1)))
        .order_by(Post::id.desc())
        .limit(2)
        .select(Post::id)
        .all(db)
        .await
        .unwrap();
    json!(ids.into_iter().map(n).collect::<Vec<_>>())
}

/// J17 counts over joins.
async fn j17(db: &Db) -> Value {
    json!({
        "joined": Author::query().join(Author::posts).count(db).await.unwrap(),
        "distinct": Author::query().join(Author::posts).distinct().count(db).await.unwrap(),
        "left": Author::query().left_join(Author::posts).count(db).await.unwrap(),
    })
}

/// J18 a belongs_to chain, inner and left: `Post.joins(author: :country)`.
async fn j18(db: &Db) -> Value {
    let inner: Vec<(Id<Post>, String)> = Post::query()
        .join(Post::author)
        .join(Author::country)
        .order_by(Post::id)
        .select((Post::id, Country::name))
        .all(db)
        .await
        .unwrap();
    let left: Vec<(Id<Post>, Option<String>)> = Post::query()
        .join(Post::author)
        .left_join(Author::country)
        .order_by(Post::id)
        .select((Post::id, Country::name))
        .all(db)
        .await
        .unwrap();
    json!({
        "inner": inner.into_iter().map(|(p, c)| json!([n(p), c])).collect::<Vec<_>>(),
        "left": left.into_iter().map(|(p, c)| json!([n(p), c])).collect::<Vec<_>>(),
    })
}
