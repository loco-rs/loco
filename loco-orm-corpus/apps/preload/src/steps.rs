//! Preload steps P01..P18 (D1860): includes vs preload vs eager_load, nested hashes, polymorphic and through preloads,
//! strict_loading at three levels. Each value is `{"v": result, "q": statements sent}`. Written from the guide alone.

use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicUsize, Ordering};

use loco_orm::prelude::*;
use serde_json::{json, Value};

use crate::schema::{
    author, Author, Category, Comment, Picture, PictureImageableRecord, Post, StrictAuthor,
    StrictPost, Tag,
};

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

pub const ALL: &[(&str, Step)] = &[
    ("P01", |db| Box::pin(counted(p01(db)))),
    ("P02", |db| Box::pin(counted(p02(db)))),
    ("P03", |db| Box::pin(counted(p03(db)))),
    ("P04", |db| Box::pin(counted(p04(db)))),
    ("P05", |db| Box::pin(counted(p05(db)))),
    ("P06", |db| Box::pin(counted(p06(db)))),
    ("P07", |db| Box::pin(counted(p07(db)))),
    ("P08", |db| Box::pin(counted(p08(db)))),
    ("P09", |db| Box::pin(counted(p09(db)))),
    ("P10", |db| Box::pin(counted(p10(db)))),
    ("P11", |db| Box::pin(counted(p11(db)))),
    ("P12", |db| Box::pin(counted(p12(db)))),
    ("P13", |db| Box::pin(counted(p13(db)))),
    ("P14", |db| Box::pin(counted(p14(db)))),
    ("P15", |db| Box::pin(counted(p15(db)))),
    ("P16", |db| Box::pin(counted(p16(db)))),
];

static QUERIES: AtomicUsize = AtomicUsize::new(0);

/// Count the statements the connection sends (reads and writes; not `BEGIN`, `PRAGMA`, `SET`).
pub fn install(db: &Db) {
    db.on_statement(|event| {
        if std::env::var_os("PRELOAD_SQL").is_some() {
            eprintln!("SQL {}", event.sql());
        }
        let sql = event.sql().trim_start().to_ascii_uppercase();
        if ["SELECT", "INSERT", "UPDATE", "DELETE", "WITH"]
            .iter()
            .any(|w| sql.starts_with(w))
        {
            QUERIES.fetch_add(1, Ordering::SeqCst);
        }
    });
}

async fn counted(step: impl Future<Output = Value>) -> Value {
    let before = QUERIES.load(Ordering::SeqCst);
    let v = step.await;
    json!({"v": v, "q": QUERIES.load(Ordering::SeqCst) - before})
}

fn sorted(mut v: Vec<String>) -> Vec<String> {
    v.sort();
    v
}

fn refusal<T>(r: Result<T>) -> Value {
    match r {
        Err(Error::StrictLoading { .. }) => json!("strict_loading"),
        Err(e) => json!(format!("{e:?}")),
        Ok(_) => json!("ok"),
    }
}

fn author_posts(a: &author::With<(author::posts,)>) -> Value {
    json!([
        a.name,
        sorted(a.posts().iter().map(|p| p.title.clone()).collect())
    ])
}

/// P01 includes with no condition on the association: a preload, one statement per association.
async fn p01(db: &Db) -> Value {
    let rows = Author::query()
        .order(Author::id)
        .includes(Author::posts)
        .all(db)
        .await
        .unwrap();
    json!(rows.iter().map(author_posts).collect::<Vec<_>>())
}

/// P02 includes with a condition on the association's table: a JOIN, one statement.
async fn p02(db: &Db) -> Value {
    let rows = Author::query()
        .eager_load(Author::posts)
        .filter(Post::published.eq(true))
        .order(Author::id)
        .all(db)
        .await
        .unwrap();
    json!(rows
        .iter()
        .map(|a| json!([
            a.name,
            sorted(a.posts().iter().map(|p| p.title.clone()).collect())
        ]))
        .collect::<Vec<_>>())
}

/// P03 includes + references: a JOIN with no condition.
async fn p03(db: &Db) -> Value {
    let rows = Author::query()
        .eager_load(Author::posts)
        .order(Author::id)
        .all(db)
        .await
        .unwrap();
    json!(rows
        .iter()
        .map(|a| json!([
            a.name,
            sorted(a.posts().iter().map(|p| p.title.clone()).collect())
        ]))
        .collect::<Vec<_>>())
}

/// P04 preload with a condition on the parent only.
async fn p04(db: &Db) -> Value {
    let rows = Author::query()
        .filter(Author::active.eq(true))
        .order(Author::id)
        .includes(Author::posts)
        .all(db)
        .await
        .unwrap();
    json!(rows.iter().map(author_posts).collect::<Vec<_>>())
}

/// P05 eager_load with no condition.
async fn p05(db: &Db) -> Value {
    p03(db).await
}

/// P06 nested hashes: posts, their comments, the commenter.
async fn p06(db: &Db) -> Value {
    let rows = Author::query()
        .order(Author::id)
        .includes(
            Author::posts
                .order(Post::id)
                .includes(Post::comments.order(Comment::id).includes(Comment::author)),
        )
        .all(db)
        .await
        .unwrap();
    json!(rows
        .iter()
        .map(|a| json!([
            a.name,
            a.posts()
                .iter()
                .map(|p| json!([
                    p.title,
                    p.comments()
                        .iter()
                        .map(|c| json!([c.body, c.author().map(|x| x.name.clone())]))
                        .collect::<Vec<_>>()
                ]))
                .collect::<Vec<_>>()
        ]))
        .collect::<Vec<_>>())
}

/// P07 several associations of one model, one of them polymorphic from the owner's side.
async fn p07(db: &Db) -> Value {
    let rows = Author::query()
        .order(Author::id)
        .includes(Author::posts)
        .includes(Author::pictures)
        .includes(Author::comments)
        .all(db)
        .await
        .unwrap();
    json!(rows
        .iter()
        .map(|a| json!([
            a.name,
            a.posts().len(),
            sorted(a.pictures().iter().map(|p| p.url.clone()).collect()),
            a.comments().len()
        ]))
        .collect::<Vec<_>>())
}

/// P08 a polymorphic belongs_to: one statement per target type.
async fn p08(db: &Db) -> Value {
    let rows = Picture::query()
        .order(Picture::id)
        .includes(Picture::imageable)
        .all(db)
        .await
        .unwrap();
    json!(rows
        .iter()
        .map(|p| match p.imageable() {
            PictureImageableRecord::Author(a) => json!([p.url, "Author", a.name]),
            PictureImageableRecord::Post(x) => json!([p.url, "Post", x.title]),
        })
        .collect::<Vec<_>>())
}

/// P09 has_many through: the join rows are read, then the targets.
async fn p09(db: &Db) -> Value {
    let rows = Post::query()
        .order(Post::id)
        .includes(Post::tags)
        .all(db)
        .await
        .unwrap();
    json!(rows
        .iter()
        .map(|p| json!([
            p.title,
            sorted(p.tags().iter().map(|t| t.name.clone()).collect())
        ]))
        .collect::<Vec<_>>())
}

/// P10 nested through under a hash.
async fn p10(db: &Db) -> Value {
    let rows = Author::query()
        .order(Author::id)
        .includes(Author::posts.order(Post::id).includes(Post::tags))
        .all(db)
        .await
        .unwrap();
    json!(rows
        .iter()
        .map(|a| json!([
            a.name,
            a.posts()
                .iter()
                .map(|p| json!([p.title, p.tags().len()]))
                .collect::<Vec<_>>()
        ]))
        .collect::<Vec<_>>())
}

/// P11 a scoped association, and a through read from the other side.
async fn p11(db: &Db) -> Value {
    let posts = Post::query()
        .order(Post::id)
        .includes(Post::good_comments)
        .all(db)
        .await
        .unwrap();
    let tags = Tag::query()
        .order(Tag::id)
        .includes(Tag::posts)
        .all(db)
        .await
        .unwrap();
    json!({
        "good": posts.iter().map(|p| json!([p.title, p.good_comments().iter().map(|c| c.score).collect::<Vec<_>>()])).collect::<Vec<_>>(),
        "tag_posts": tags.iter().map(|t| json!([t.name, sorted(t.posts().iter().map(|p| p.title.clone()).collect())])).collect::<Vec<_>>(),
    })
}

/// P12 includes of a polymorphic through a hash, with the owner's own associations.
async fn p12(db: &Db) -> Value {
    let rows = Post::query()
        .order(Post::id)
        .includes(Post::pictures)
        .includes(Post::category)
        .includes(Post::author)
        .all(db)
        .await
        .unwrap();
    let _ = Category::query();
    json!(rows
        .iter()
        .map(|p| json!([
            p.title,
            p.pictures()
                .iter()
                .map(|x| x.url.clone())
                .collect::<Vec<_>>(),
            p.category().map(|c| c.name.clone()),
            p.author().name
        ]))
        .collect::<Vec<_>>())
}

/// P13 Preloader over rows in hand.
async fn p13(db: &Db) -> Value {
    let authors = Author::query().order(Author::id).all(db).await.unwrap();
    let rows = Author::query()
        .includes(Author::posts)
        .preload_onto(authors, db)
        .await
        .unwrap();
    json!(rows.iter().map(author_posts).collect::<Vec<_>>())
}

/// P14 strict_loading on a relation reaches the preloaded rows; a lazy read of anything not preloaded is refused.
async fn p14(db: &Db) -> Value {
    let authors = Author::query()
        .strict_loading()
        .includes(Author::posts.includes(Post::comments))
        .order(Author::id)
        .all(db)
        .await
        .unwrap();
    let p1 = &authors[0].posts()[0];
    json!({
        "posts": authors[0].posts().len(),
        "comments": p1.comments().len(),
        "lazy_category": refusal(p1.related(Post::category).sole(db).await),
        "lazy_author_comments": refusal(authors[0].related(Author::comments).all(db).await),
        "marked": p1.is_strict_loading(),
    })
}

/// P15 strict_loading by default on a model.
async fn p15(db: &Db) -> Value {
    let sp = StrictPost::query()
        .order(StrictPost::id)
        .first(db)
        .await
        .unwrap()
        .unwrap();
    let loaded = StrictPost::query()
        .includes(StrictPost::author)
        .order(StrictPost::id)
        .first(db)
        .await
        .unwrap()
        .unwrap();
    json!({
        "lazy": refusal(sp.related(StrictPost::author).sole(db).await),
        "preloaded": loaded.author().name,
        "lazy_has_many": refusal(sp.related(StrictPost::comments).all(db).await),
        "flag": sp.is_strict_loading(),
    })
}

/// P16 strict_loading on one association: the lazy read of it is refused, a preload is not.
async fn p16(db: &Db) -> Value {
    let a = StrictAuthor::query()
        .order(StrictAuthor::id)
        .first(db)
        .await
        .unwrap()
        .unwrap();
    let pre = StrictAuthor::query()
        .includes(StrictAuthor::posts)
        .order(StrictAuthor::id)
        .first(db)
        .await
        .unwrap()
        .unwrap();
    json!({
        "lazy": refusal(a.related(StrictAuthor::posts).all(db).await),
        "preload": pre.posts().len(),
        "marked": pre.posts()[0].is_strict_loading(),
    })
}
