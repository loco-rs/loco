//! Workload steps for the `json` app: `Serializable` (Rails `as_json` / `to_json` /
//! `serializable_hash` with `only`, `except`, `methods`, `include`), JSON columns, nil handling.
//! Each returns the JSON `value` the SPEC defines.

use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};

use loco_orm::prelude::*;
use loco_orm::{to_json_list, Serializable, Spec};
use serde_json::{json, Value};

use crate::schema::{Author, Comment, Post, PostDoc};

pub static PG: AtomicBool = AtomicBool::new(false);
pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

pub const ALL: &[(&str, Step)] = &[
    ("J01", |db| Box::pin(j01(db))),
    ("J02", |db| Box::pin(j02(db))),
    ("J03", |db| Box::pin(j03(db))),
    ("J04", |db| Box::pin(j04(db))),
    ("J05", |db| Box::pin(j05(db))),
    ("J06", |db| Box::pin(j06(db))),
    ("J07", |db| Box::pin(j07(db))),
    ("J08", |db| Box::pin(j08(db))),
    ("J09", |db| Box::pin(j09(db))),
    ("J10", |db| Box::pin(j10(db))),
    ("J11", |db| Box::pin(j11(db))),
    ("J12", |db| Box::pin(j12(db))),
];

fn pg() -> bool {
    PG.load(Ordering::Relaxed)
}

/// The text a `to_json` produced, as a value (the diff canonicalises key order).
fn val(text: loco_orm::Result<String>) -> Value {
    match text {
        Ok(t) => serde_json::from_str(&t).unwrap(),
        Err(e) => json!({"error": e.label()}),
    }
}

/// J01 `as_json` of whole rows: every column, NULLs, decimal, timestamp, boolean, a JSON column.
async fn j01(db: &Db) -> Value {
    let posts = Post::query().order(Post::id).all(db).await.unwrap();
    let authors = Author::query().order(Author::id).all(db).await.unwrap();
    json!({
        "posts": posts.iter().map(|p| val(Serializable::new(p).to_json())).collect::<Vec<_>>(),
        "authors": authors.iter().map(|a| val(Serializable::new(a).to_json())).collect::<Vec<_>>(),
    })
}

/// J02 `only:`, J03 `except:`, `only` beats `except`.
async fn j02(db: &Db) -> Value {
    let post = Post::find(Id::new(1), db).await.unwrap();
    json!({
        "only": val(Serializable::new(&post).only(Post::id).only(Post::title).to_json()),
        "except": val(Serializable::new(&post).except(Post::body).except(Post::meta).to_json()),
        "both": val(Serializable::new(&post).only(Post::id).only(Post::title).except(Post::title).to_json()),
    })
}

/// J03 `methods:` computed keys, with `only`.
async fn j03(db: &Db) -> Value {
    let post = Post::find(Id::new(1), db).await.unwrap();
    let words = |p: &Post| {
        p.body
            .as_deref()
            .map_or(0, |b| b.split_whitespace().count())
    };
    let shout = |p: &Post| p.title.to_uppercase();
    let s = Serializable::new(&post)
        .only(Post::id)
        .method("word_count", words)
        .unwrap()
        .method("shout", shout)
        .unwrap();
    let nil = Post::find(Id::new(4), db).await.unwrap();
    let n = Serializable::new(&nil)
        .only(Post::id)
        .method("word_count", words)
        .unwrap();
    json!({"post": val(s.to_json()), "nil_body": val(n.to_json())})
}

/// J04 `include:` of a belongs_to and a has_many, each with its own only/except.
async fn j04(db: &Db) -> Value {
    let post = Post::query()
        .includes(Post::author)
        .includes(Post::comments)
        .find(Id::new(1), db)
        .await
        .unwrap();
    let s = Serializable::<_, Post>::of(&post)
        .only(Post::id)
        .only(Post::title)
        .include(
            Post::author,
            Spec::new().only(Author::name).only(Author::karma),
        )
        .include(Post::comments, Spec::new().except(Comment::post_id));
    val(s.to_json())
}

/// J05 nested `include:` (author -> posts -> comments).
async fn j05(db: &Db) -> Value {
    let author = Author::query()
        .includes(Author::posts.includes(Post::comments))
        .find(Id::new(1), db)
        .await
        .unwrap();
    let s = Serializable::<_, Author>::of(&author)
        .only(Author::id)
        .only(Author::name)
        .include(
            Author::posts,
            Spec::new()
                .only(Post::id)
                .only(Post::title)
                .include(Post::comments, Spec::new().only(Comment::body)),
        );
    val(s.to_json())
}

/// J06 nil handling: a post without an author (`null`), an author without posts (`[]`), NULL
/// columns, a comment without an author.
async fn j06(db: &Db) -> Value {
    let orphan = Post::query()
        .includes(Post::author)
        .includes(Post::comments)
        .find(Id::new(4), db)
        .await
        .unwrap();
    let a = Serializable::<_, Post>::of(&orphan)
        .only(Post::id)
        .only(Post::body)
        .only(Post::price)
        .include(Post::author, Spec::new().only(Author::name))
        .include(Post::comments, Spec::new().only(Comment::id));
    let quiet = Author::query()
        .includes(Author::posts)
        .find(Id::new(4), db)
        .await
        .unwrap();
    let b = Serializable::<_, Author>::of(&quiet)
        .only(Author::email)
        .only(Author::bio)
        .include(Author::posts, Spec::new().only(Post::id));
    let bo = Author::find(Id::new(2), db).await.unwrap();
    let c = Comment::find(Id::new(2), db).await.unwrap();
    json!({
        "orphan": val(a.to_json()),
        "no_posts": val(b.to_json()),
        "bo": val(Serializable::new(&bo).to_json()),
        "comment": val(Serializable::new(&c).to_json()),
    })
}

/// J07 JSON columns round trip: an object, an array, JSON null, unicode, wide integers, nesting.
async fn j07(db: &Db) -> Value {
    let docs = [
        json!({"k": "v", "n": [1, 2.5, null, true], "nested": {"a": {"b": []}}}),
        json!([1, "two", {"three": 3}]),
        json!(null),
        json!({"uni": "ü✓\u{1F600}", "big": 9007199254740993_i64, "esc": "q\"\\/\n"}),
        json!("a bare string"),
        json!(42),
    ];
    let mut out = Vec::new();
    for d in docs {
        let created = Post::new()
            .set(Post::title, "doc")
            .set(Post::published, false)
            .set(Post::meta, Json(d.clone()))
            .set(Post::created_at, db.now())
            .create(db)
            .await
            .unwrap();
        let back = Post::find(created.id, db).await.unwrap();
        out.push(json!({"in": d, "out": val(Serializable::new(&back).only(Post::meta).to_json())}));
    }
    // Update a column in place and read it again.
    let mut p = Post::find(Id::new(2), db).await.unwrap();
    p = p
        .change()
        .set(Post::meta, Json(json!({"replaced": true})))
        .update(db)
        .await
        .unwrap();
    json!({"round_trip": out, "updated": val(Serializable::new(&p).only(Post::meta).to_json())})
}

/// J08 `root:` (`include_root_in_json`) on one record and a list.
async fn j08(db: &Db) -> Value {
    let posts = Post::query()
        .order(Post::id)
        .limit(2)
        .all(db)
        .await
        .unwrap();
    let spec = Spec::<Post>::new().only(Post::id).only(Post::title);
    json!({
        "root": val(Serializable::new(&posts[0]).only(Post::id).root("post").to_json()),
        "list": val(to_json_list(&posts, &spec, None)),
        "list_root": val(to_json_list(&posts, &spec, Some("post"))),
    })
}

/// J09 a list with includes: every author, their posts' titles.
async fn j09(db: &Db) -> Value {
    let authors = Author::query()
        .order(Author::id)
        .includes(Author::posts)
        .all(db)
        .await
        .unwrap();
    let spec = Spec::<Author>::new().only(Author::name).include(
        Author::posts,
        Spec::new().only(Post::title).only(Post::published),
    );
    val(to_json_list(&authors, &spec, None))
}

/// J10 `serializable_hash` of `except` on every level of an include, and an unknown-free empty
/// `only` list (Rails: no `only` means every column).
async fn j10(db: &Db) -> Value {
    let p = Post::query()
        .includes(Post::comments)
        .find(Id::new(1), db)
        .await
        .unwrap();
    let s = Serializable::<_, Post>::of(&p)
        .except(Post::body)
        .except(Post::meta)
        .except(Post::created_at)
        .include(
            Post::comments,
            Spec::new().except(Comment::body).except(Comment::post_id),
        );
    val(s.to_json())
}

/// J11 (PostgreSQL) a jsonb document: write, read, and serialize it.
async fn j11(db: &Db) -> Value {
    if !pg() {
        return json!({"skipped": "postgres-only"});
    }
    let doc = json!({"a": 1, "b": [true, null, {"c": "d"}], "z": {"y": {"x": 0.5}}});
    PostDoc::new()
        .set(PostDoc::post_id, Id::new(1))
        .set(PostDoc::doc, Json(doc.clone()))
        .create(db)
        .await
        .unwrap();
    let back = PostDoc::find(Id::new(1), db).await.unwrap();
    json!({"in": doc, "out": val(Serializable::new(&back).to_json())})
}

/// J12 `methods:` inside an `include:` entry, on a has_many and a belongs_to, with `only`.
async fn j12(db: &Db) -> Value {
    let post = Post::query()
        .includes(Post::author)
        .includes(Post::comments)
        .find(Id::new(1), db)
        .await
        .unwrap();
    let s = Serializable::<_, Post>::of(&post)
        .only(Post::id)
        .include(
            Post::author,
            Spec::new()
                .only(Author::name)
                .method("display_name", |a: &Author| {
                    format!("{} <{}>", a.name, a.email.as_deref().unwrap_or("-"))
                }),
        )
        .include(
            Post::comments,
            Spec::new()
                .only(Comment::id)
                .method("loud", |c: &Comment| c.body.to_uppercase())
                .method("score_or_zero", |c: &Comment| c.score.unwrap_or(0)),
        );
    val(s.to_json())
}
