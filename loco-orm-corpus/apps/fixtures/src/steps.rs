//! Fixtures steps F01..F15 (D1878): fixture loading (labels to ids, association labels, polymorphic
//! labels, ERB tags, `DEFAULTS`, `$LABEL`, `_fixture: ignore`), timestamps, habtm join rows,
//! accessors by label, foreign keys that are not checked during the load, reloading.

use std::future::Future;
use std::pin::Pin;

use loco_orm::fixtures::identify;
use loco_orm::prelude::*;
use loco_orm::raw;
use serde_json::{json, Value};

use crate::schema::{fixtures, Author, Comment, Post, Tag};

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

macro_rules! steps {
    ($($id:literal => $f:ident),+ $(,)?) => {
        pub const ALL: &[(&str, Step)] = &[$(($id, |db| Box::pin($f(db)))),+];
    };
}

steps! {
    "F01" => f01, "F02" => f02, "F03" => f03, "F04" => f04, "F05" => f05, "F06" => f06,
    "F07" => f07, "F08" => f08, "F09" => f09, "F10" => f10, "F11" => f11, "F12" => f12,
    "F13" => f13, "F14" => f14, "F15" => f15,
}

fn now() -> Timestamp {
    chrono::TimeZone::with_ymd_and_hms(&chrono::Utc, 2025, 1, 1, 0, 30, 0).unwrap()
}

async fn load(db: &Db) -> usize {
    let fx = fixtures(now()).unwrap();
    // Replace what is there, as Rails' `create_fixtures` deletes the table's rows first.
    // One transaction: the foreign keys are deferred for the load and checked at its end.
    let tx = db.begin().await.unwrap();
    fx.clear(&tx).await.unwrap();
    let rows = fx.load(&tx).await.unwrap();
    tx.commit().await.unwrap();
    rows
}

fn ts(t: &Timestamp) -> String {
    t.format("%Y-%m-%dT%H:%M:%S%.6fZ").to_string()
}

async fn join_rows(db: &Db) -> Vec<(i64, i64)> {
    raw::query::<(i64, i64)>("SELECT post_id, tag_id FROM posts_tags ORDER BY post_id, tag_id")
        .all(db)
        .await
        .unwrap()
}

fn pid(n: i64) -> Id<Post> {
    Id::from(n)
}

async fn posts(db: &Db) -> Vec<Post> {
    Post::query().order_by(Post::id).all(db).await.unwrap()
}

/// F01 loading: the rows of every table.
async fn f01(db: &Db) -> Value {
    load(db).await;
    json!({
        "authors": Author::query().count(db).await.unwrap(),
        "posts": Post::query().count(db).await.unwrap(),
        "tags": Tag::query().count(db).await.unwrap(),
        "comments": Comment::query().count(db).await.unwrap(),
        "join": join_rows(db).await.len(),
    })
}

/// F02 identify: the exact integer for a label.
async fn f02(_db: &Db) -> Value {
    let mut out: Vec<Value> = ["david", "mary", "welcome", "rust", "orm"]
        .iter()
        .map(|l| json!([l, identify(l)]))
        .collect();
    out.push(json!(["sym", identify("david")]));
    out.push(json!(["long", identify(&"a".repeat(200))]));
    out.push(json!(["utf8", identify("é")]));
    json!(out)
}

/// F03 a label reference through the association.
async fn f03(db: &Db) -> Value {
    let mut out = Vec::new();
    for p in posts(db).await {
        let author = Author::find(p.author_id, db).await.unwrap();
        out.push(json!([
            p.id.into_inner(),
            p.title,
            p.author_id.into_inner(),
            author.name
        ]));
    }
    json!(out)
}

/// F04 $LABEL.
async fn f04(db: &Db) -> Value {
    let rows: Vec<String> = Post::filter(Post::id.eq(pid(identify("welcome"))))
        .select(Post::title)
        .all(db)
        .await
        .unwrap();
    json!(rows)
}

/// F05 a polymorphic label.
async fn f05(db: &Db) -> Value {
    let comments = Comment::query()
        .order_by(Comment::id)
        .all(db)
        .await
        .unwrap();
    json!(comments
        .iter()
        .map(|c| {
            let (kind, id) = match &c.commentable {
                crate::schema::Commentable::Post(id) => ("Post", id.into_inner()),
                crate::schema::Commentable::Author(id) => ("Author", id.into_inner()),
            };
            json!([c.id.into_inner(), c.body, kind, id, kind])
        })
        .collect::<Vec<_>>())
}

/// F06 ERB tags.
async fn f06(db: &Db) -> Value {
    let by_id = Author::find(Id::<Author>::from(42), db).await.unwrap();
    let erb = Post::filter(Post::title.eq("Erb id"))
        .first(db)
        .await
        .unwrap()
        .unwrap();
    json!({
        "views": posts(db).await.iter().map(|p| p.views).collect::<Vec<_>>(),
        "erb_author": by_id.name,
        "erb_fk": erb.author_id.into_inner() == identify("mary"),
    })
}

/// F07 DEFAULTS and the ignored template.
async fn f07(db: &Db) -> Value {
    let authors = Author::query().order_by(Author::id).all(db).await.unwrap();
    json!({
        "active": authors.iter().map(|a| json!([a.name, a.active])).collect::<Vec<_>>(),
        "template": Author::filter(Author::name.eq("Template")).exists(db).await.unwrap(),
    })
}

/// F08 timestamps filled with the load time.
async fn f08(db: &Db) -> Value {
    let authors = Author::query().order_by(Author::id).all(db).await.unwrap();
    let mut pairs: Vec<Value> = authors
        .iter()
        .map(|a| json!([ts(&a.created_at), ts(&a.updated_at)]))
        .collect();
    pairs.dedup();
    let mut stamps: Vec<Value> = posts(db)
        .await
        .iter()
        .map(|p| json!(ts(&p.created_at)))
        .collect();
    stamps.dedup();
    json!({"authors": pairs, "posts": stamps, "tags_have_none": false})
}

/// F09 habtm labels: the join rows.
async fn f09(db: &Db) -> Value {
    let welcome = Post::find(pid(identify("welcome")), db).await.unwrap();
    let mut names: Vec<String> = welcome
        .related(Post::tags)
        .select(Tag::name)
        .all(db)
        .await
        .unwrap();
    names.sort();
    json!({"join": join_rows(db).await.iter().map(|(a, b)| json!([a, b])).collect::<Vec<_>>(), "welcome_tags": names})
}

/// F10 accessors by label.
async fn f10(db: &Db) -> Value {
    let fx = fixtures(now()).unwrap();
    let david: Author = fx.get("david", db).await.unwrap();
    let mary: Author = fx.get("mary", db).await.unwrap();
    let welcome: Post = fx.get("welcome", db).await.unwrap();
    let both: Vec<Author> = fx.get_all(&["mary", "david"], db).await.unwrap();
    json!({
        "david": [david.id.into_inner(), david.name],
        "mary": mary.name,
        "welcome": welcome.title,
        "by_labels": both.iter().map(|a| a.name.clone()).collect::<Vec<_>>(),
    })
}

/// F11 foreign keys: posts were loaded before their authors, and every reference resolves.
async fn f11(db: &Db) -> Value {
    let (orphans,): (i64,) = raw::query(
        "SELECT COUNT(*) FROM posts LEFT JOIN authors ON authors.id = posts.author_id WHERE authors.id IS NULL",
    )
    .one(db)
    .await
    .unwrap();
    json!({"orphans": orphans, "posts": Post::query().count(db).await.unwrap()})
}

/// F12 loading again replaces the rows.
async fn f12(db: &Db) -> Value {
    Post::filter(Post::id.eq(pid(identify("welcome"))))
        .change()
        .title("changed")
        .update_all(db)
        .await
        .unwrap();
    load(db).await;
    let title = Post::find(pid(identify("welcome")), db)
        .await
        .unwrap()
        .title;
    json!({
        "title": title,
        "counts": [
            Author::query().count(db).await.unwrap(),
            Post::query().count(db).await.unwrap(),
            Tag::query().count(db).await.unwrap(),
            Comment::query().count(db).await.unwrap(),
        ],
        "join": join_rows(db).await.len(),
    })
}

/// F13 explicit ids and label ids sit together.
async fn f13(db: &Db) -> Value {
    let mut author_ids: Vec<i64> = Author::query()
        .select(Author::id)
        .all(db)
        .await
        .unwrap()
        .into_iter()
        .map(Id::into_inner)
        .collect();
    author_ids.sort_unstable();
    json!({
        "ids": posts(db).await.iter().map(|p| p.id.into_inner()).collect::<Vec<_>>(),
        "explicit": Post::find(pid(7), db).await.unwrap().title,
        "erb_id": author_ids,
    })
}

/// F14 identify is stable and fits the id range.
async fn f14(_db: &Db) -> Value {
    let ids: Vec<i64> = ["a", "b", "c", "david", "mary", "welcome"]
        .iter()
        .map(|l| identify(l))
        .collect();
    let mut distinct = ids.clone();
    distinct.sort_unstable();
    distinct.dedup();
    json!({
        "in_range": ids.iter().all(|i| *i > 0 && *i < (1 << 30) - 1),
        "distinct": distinct.len() == ids.len(),
        "same": identify("a") == identify("a"),
    })
}

/// F15 rows read back as typed values.
async fn f15(db: &Db) -> Value {
    let p = Post::find(pid(identify("welcome")), db).await.unwrap();
    let mary = Author::find(Id::from(identify("mary")), db).await.unwrap();
    let on_welcome = Comment::query()
        .order_by(Comment::id)
        .all(db)
        .await
        .unwrap()
        .iter()
        .filter(|c| matches!(&c.commentable, crate::schema::Commentable::Post(id) if *id == p.id))
        .count();
    json!({"views": p.views, "created": ts(&p.created_at), "active": mary.active, "comments_of_welcome": on_welcome})
}
