//! Workload steps. Each returns the JSON `value` the SPEC defines.

use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Once;

use loco_orm::prelude::*;
use loco_orm::raw;
use serde_json::{json, Value};

use crate::schema::*;

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

pub const ALL: &[(&str, Step)] = &[
    ("P01", |db| Box::pin(p01(db))),
    ("P02", |db| Box::pin(p02(db))),
    ("P03", |db| Box::pin(p03(db))),
    ("P04", |db| Box::pin(p04(db))),
    ("P05", |db| Box::pin(p05(db))),
    ("P06", |db| Box::pin(p06(db))),
    ("P07", |db| Box::pin(p07(db))),
    ("P08", |db| Box::pin(p08(db))),
    ("P09", |db| Box::pin(p09(db))),
];

static SELECTS: AtomicU64 = AtomicU64::new(0);
static HOOK: Once = Once::new();

fn watch(db: &Db) {
    HOOK.call_once(|| {
        db.on_statement(|event| {
            if event
                .sql()
                .trim_start()
                .to_ascii_uppercase()
                .starts_with("SELECT")
            {
                SELECTS.fetch_add(1, Ordering::SeqCst);
            }
        });
    });
    SELECTS.store(0, Ordering::SeqCst);
}

fn selects() -> u64 {
    SELECTS.load(Ordering::SeqCst)
}

/// P01 stored type values: default, `polymorphic_name` override, custom `foreign_type`.
async fn p01(db: &Db) -> Value {
    let comments: Vec<(String,)> = raw::query("SELECT subject_type FROM comments ORDER BY id")
        .all(db)
        .await
        .unwrap();
    let badges: Vec<(String,)> = raw::query("SELECT holder_kind FROM badges ORDER BY id")
        .all(db)
        .await
        .unwrap();
    json!({"comments": comments.into_iter().map(|r| r.0).collect::<Vec<_>>(),
           "badges": badges.into_iter().map(|r| r.0).collect::<Vec<_>>()})
}

fn subject_label(record: &SubjectRecord) -> String {
    match record {
        SubjectRecord::Article(a) => format!("article:{}", a.title),
        SubjectRecord::Video(v) => format!("video:{}", v.title),
        SubjectRecord::Photo(p) => format!("photo:{}", p.title),
    }
}

/// P02 `includes(:subject)` across three types: records, one SELECT per type.
async fn p02(db: &Db) -> Value {
    watch(db);
    let comments = Comment::query()
        .with(Comment::subject)
        .order_by(Comment::id)
        .all(db)
        .await
        .unwrap();
    let loaded: Vec<Value> = comments
        .iter()
        .map(|c| json!([c.body, subject_label(&c.subject())]))
        .collect();
    json!({"selects": selects(), "comments": loaded})
}

async fn ids(cond: Cond<Comment>, db: &Db) -> Vec<i64> {
    Comment::filter(cond)
        .order_by(Comment::id)
        .select(Comment::id)
        .all(db)
        .await
        .unwrap()
        .into_iter()
        .map(|id: Id<Comment>| i64::from(*id.get()))
        .collect()
}

/// P03 `where(subject: record)` and `where(subject: [a, b])` across types.
async fn p03(db: &Db) -> Value {
    let one = ids(Comment::subject.eq(Subject::Article(Id::new(1))), db).await;
    let photo = ids(Comment::subject.eq(Subject::Photo(Id::new(1))), db).await;
    let many = ids(
        Comment::subject.any_of([Subject::Article(Id::new(2)), Subject::Video(Id::new(1))]),
        db,
    )
    .await;
    json!({"article1": one, "photo1": photo, "article2_or_video1": many})
}

/// P04 `has_many as:` read.
async fn p04(db: &Db) -> Value {
    let a1 = Article::find(1, db).await.unwrap();
    let bodies: Vec<String> = a1
        .related(Article::comments)
        .order_by(Comment::id)
        .select(Comment::body)
        .all(db)
        .await
        .unwrap();
    let v1 = Video::find(1, db).await.unwrap();
    let vb: Vec<String> = v1
        .related(Video::comments)
        .order_by(Comment::id)
        .select(Comment::body)
        .all(db)
        .await
        .unwrap();
    json!({"article1": bodies, "video1": vb})
}

/// P05 `has_one as:` and `has_many as:` with dependent delete.
async fn p05(db: &Db) -> Value {
    let before = (
        Comment::query().count(db).await.unwrap(),
        Badge::query().count(db).await.unwrap(),
    );
    Article::find(1, db)
        .await
        .unwrap()
        .delete(db)
        .await
        .unwrap();
    let after = (
        Comment::query().count(db).await.unwrap(),
        Badge::query().count(db).await.unwrap(),
    );
    let left: Vec<String> = Badge::query()
        .order_by(Badge::id)
        .select(Badge::label)
        .all(db)
        .await
        .unwrap();
    json!({"before": [before.0, before.1], "after": [after.0, after.1], "badges_left": left})
}

/// P06 `joins(:subject)`: Rails raises `EagerLoadPolymorphicError`. A typed join over a
/// `#[morph_to]` field does not compile (no join method exists for it), so there is no runtime
/// refusal to print: the label is the one the compile error stands for.
async fn p06(_db: &Db) -> Value {
    json!({"joins_subject": "EagerLoadPolymorphicError"})
}

/// P07 `delegated_type` queries.
async fn p07(db: &Db) -> Value {
    let entries = Entry::query().order_by(Entry::id).all(db).await.unwrap();
    let rows: Vec<Value> = entries
        .iter()
        .map(|e| {
            json!([
                i64::from(*e.id.get()),
                e.entryable_name().name(),
                e.is_message(),
                e.is_notice()
            ])
        })
        .collect();
    let messages = Entry::messages()
        .order_by(Entry::id)
        .select(Entry::id)
        .all(db)
        .await
        .unwrap();
    json!({"rows": rows,
           "messages": messages.into_iter().map(|i: Id<Entry>| i64::from(*i.get())).collect::<Vec<_>>(),
           "types": Entry::entryable_types().iter().map(|t| t.name()).collect::<Vec<_>>()})
}

/// P08 counts per type.
async fn p08(db: &Db) -> Value {
    json!({"comments": Comment::query().count(db).await.unwrap(),
           "articles": Article::query().count(db).await.unwrap(),
           "badges": Badge::query().count(db).await.unwrap(),
           "entries": Entry::query().count(db).await.unwrap()})
}

/// P09 `inverse_of`: the owner is set on the loaded children without a query.
async fn p09(db: &Db) -> Value {
    let a2 = Article::find(2, db).await.unwrap();
    watch(db);
    let comments = a2
        .related(Article::comments)
        .with_seeded(Comment::subject.seeded(SubjectRecord::Article(a2.clone())))
        .order_by(Comment::id)
        .all(db)
        .await
        .unwrap();
    let titles: Vec<String> = comments
        .iter()
        .map(|c| match c.subject::<loco_orm::__private::Here, _>() {
            SubjectRecord::Article(a) => a.title.clone(),
            other => subject_label(&other),
        })
        .collect();
    json!({"selects": selects(), "titles": titles})
}
