//! Workload steps. Each returns a JSON value (the SPEC defines it).

use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::AtomicBool;

use loco_orm::prelude::*;
use serde_json::{json, Value};

use crate::schema::{Comment, Entry, EntryEntryableClass, Message, Post, Receipt};

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

/// True when the run is against PostgreSQL (kept for the harness; no step differs).
pub static PG: AtomicBool = AtomicBool::new(false);

macro_rules! steps {
    ($($id:literal => $f:ident),+ $(,)?) => {
        pub const ALL: &[(&str, Step)] = &[$(($id, |db| Box::pin($f(db)))),+];
    };
}

steps! { "T01" => t01, "T02" => t02, "T03" => t03, "T04" => t04, "T05" => t05, "T06" => t06, "T07" => t07, "T08" => t08 }

async fn entries(db: &Db) -> Vec<Entry> {
    Entry::query().order(Entry::id).all(db).await.unwrap()
}

/// T01 `entryable_class`, `entryable_name`, and the predicates, for every stored entry.
async fn t01(db: &Db) -> Value {
    let out: Vec<Value> = entries(db)
        .await
        .iter()
        .map(|e| {
            json!({"id": *e.id.get(), "class": e.entryable_class().name(), "name": e.entryable_name().singular(),
                   "message?": e.is_message(), "comment?": e.is_comment(), "post?": e.is_post()})
        })
        .collect();
    json!(out)
}

/// T02 the scopes `Entry.messages`, `Entry.comments` (and `posts` of the second declaration).
async fn t02(db: &Db) -> Value {
    let ids = |v: Vec<Entry>| v.into_iter().map(|e| *e.id.get()).collect::<Vec<_>>();
    json!({"messages": ids(Entry::messages().order(Entry::id).all(db).await.unwrap()),
           "comments": ids(Entry::comments().order(Entry::id).all(db).await.unwrap()),
           "posts": ids(Entry::posts().order(Entry::id).all(db).await.unwrap())})
}

/// T03 `message_id`, `comment_id` and the loads: nil when the entry is of the other type.
async fn t03(db: &Db) -> Value {
    let mut out = vec![];
    for e in entries(db).await {
        out.push(json!({"id": *e.id.get(),
            "message_id": e.message_id().map(|i| *i.get()), "comment_id": e.comment_id().map(|i| *i.get()),
            "message": e.message(db).await.unwrap().map(|m| m.subject),
            "comment": e.comment(db).await.unwrap().map(|c| c.body)}));
    }
    json!(out)
}

/// T04 the second declaration over the same columns: `thing_class` reads the stored class whichever it is.
async fn t04(db: &Db) -> Value {
    let out: Vec<Value> = entries(db)
        .await
        .iter()
        .map(|e| json!({"id": *e.id.get(), "thing_class": e.thing_class().name(), "post?": e.is_post()}))
        .collect();
    json!(out)
}

/// T05 `entryable_types`, `thing_types` and `build_entryable`.
async fn t05(_db: &Db) -> Value {
    json!({"entryable_types": Entry::entryable_types().iter().map(|c| c.name()).collect::<Vec<_>>(),
           "thing_types": Entry::thing_types().iter().map(|c| c.name()).collect::<Vec<_>>(),
           "build_message": Entry::build_entryable(EntryEntryableClass::Message).class().name(),
           "build_comment": Entry::build_entryable(EntryEntryableClass::Comment).class().name()})
}

/// T06 creating entries through each delegate: the stored type and key.
async fn t06(db: &Db) -> Value {
    let m = Message::new()
        .set(Message::subject, "new msg")
        .create(db)
        .await
        .unwrap();
    let c = Comment::new()
        .set(Comment::body, "new comment")
        .create(db)
        .await
        .unwrap();
    let em = Entry::new()
        .set_morph(Entry::entryable, m.id)
        .create(db)
        .await
        .unwrap();
    let ec = Entry::new()
        .set_morph(Entry::entryable, c.id)
        .create(db)
        .await
        .unwrap();
    json!({"entry_message": [em.entryable_class().name(), em.message_id().map(|i| *i.get())],
           "entry_comment": [ec.entryable_class().name(), ec.comment_id().map(|i| *i.get())],
           "counts": [Entry::query().count(db).await.unwrap(), Message::query().count(db).await.unwrap(), Comment::query().count(db).await.unwrap()]})
}

/// T07 deleting an entry leaves its delegate (no `dependent:`), and a delegate can be deleted under an entry.
async fn t07(db: &Db) -> Value {
    let e = Entry::filter(Entry::id.eq(Id::<Entry>::new(1)))
        .first(db)
        .await
        .unwrap()
        .unwrap();
    e.destroy(db).await.unwrap();
    let _ = Post::query().count(db).await;
    json!({"entries": Entry::query().count(db).await.unwrap(), "messages": Message::query().count(db).await.unwrap()})
}

/// T08 `delegated_type .., dependent: :destroy`: destroying the receipt destroys its message, not the other one.
async fn t08(db: &Db) -> Value {
    let r = Receipt::filter(Receipt::id.eq(Id::<Receipt>::new(1)))
        .first(db)
        .await
        .unwrap()
        .unwrap();
    r.destroy(db).await.unwrap();
    json!({"receipts": Receipt::query().count(db).await.unwrap(), "messages": Message::query().count(db).await.unwrap(),
           "comments": Comment::query().count(db).await.unwrap()})
}
