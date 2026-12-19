//! Workload steps. Each returns the JSON `value` of CONVENTIONS section 3.

use std::future::Future;
use std::pin::Pin;

use loco_orm::prelude::*;
use loco_orm::sql::*;
use serde_json::{json, Value};

use crate::schema::*;

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

pub const ALL: &[(&str, Step)] = &[
    ("A01", |db| Box::pin(a01(db))),
    ("A02", |db| Box::pin(a02(db))),
    ("A03", |db| Box::pin(a03(db))),
    ("A04", |db| Box::pin(a04(db))),
    ("A05", |db| Box::pin(a05(db))),
    ("A06", |db| Box::pin(a06(db))),
    ("A07", |db| Box::pin(a07(db))),
    ("A08", |db| Box::pin(a08(db))),
];

fn row(a: &Article) -> Value {
    json!({"id": a.id.get(), "title": a.title, "summary": a.summary, "hits": a.hits})
}

fn ids<T>(v: &[Id<T>]) -> Vec<i64> {
    v.iter().map(|i| *i.get()).collect()
}

/// A01 create and update through the alias names: the columns are written.
async fn a01(db: &Db) -> Value {
    let a = Article::new()
        .set(Article::heading, "Hello")
        .set(Article::blurb, "b")
        .set(Article::reads, 3)
        .create(db)
        .await
        .unwrap();
    let b = Article::new()
        .set(Article::heading, "Only")
        .create(db)
        .await
        .unwrap();
    let c = a
        .change()
        .set(Article::heading, "Bye")
        .set(Article::reads, Article::reads + 1)
        .update(db)
        .await
        .unwrap();
    json!({"created": row(&a), "defaults": row(&b), "updated": row(&c)})
}

/// A02 conditions, order, pluck, group and select with the alias.
async fn a02(db: &Db) -> Value {
    let by_heading = Article::filter(Article::heading.eq("Alpha"))
        .order(Article::id)
        .ids(db)
        .await
        .unwrap();
    let in_list = Article::filter(Article::heading.in_list(["Beta", "Gamma"]))
        .order(Article::id)
        .ids(db)
        .await
        .unwrap();
    let ordered = Article::query()
        .order(Article::reads.desc())
        .order(Article::id)
        .limit(3)
        .ids(db)
        .await
        .unwrap();
    let plucked: Vec<(String, i32)> = Article::query()
        .order(Article::id)
        .limit(3)
        .select((Article::heading, Article::reads))
        .all(db)
        .await
        .unwrap();
    let grouped: Vec<(String, i64)> = Article::query()
        .group(Article::heading)
        .order(Article::heading)
        .select((Article::heading, count()))
        .all(db)
        .await
        .unwrap();
    let nulls = Article::filter(Article::blurb.is_null())
        .ids(db)
        .await
        .unwrap();
    json!({"by_heading": ids(&by_heading), "in_list": ids(&in_list), "ordered": ids(&ordered), "pluck": plucked,
           "group": grouped, "null_blurb": ids(&nulls)})
}

/// A03 aggregates, exists and find_by with the alias.
async fn a03(db: &Db) -> Value {
    let total: Option<i64> = Article::query()
        .select(sum(Article::reads))
        .one(db)
        .await
        .unwrap();
    let top: Option<i32> = Article::query()
        .select(max(Article::reads))
        .one(db)
        .await
        .unwrap();
    let found = Article::find_by(Article::heading.eq("Gamma"), db)
        .await
        .unwrap()
        .map(|a| *a.id.get());
    let exists = Article::filter(Article::heading.eq("Delta"))
        .exists(db)
        .await
        .unwrap();
    let between = Article::filter(Article::reads.between(2, 6))
        .order(Article::id)
        .ids(db)
        .await
        .unwrap();
    json!({"sum": total, "max": top, "find_by": found, "exists": exists, "between": ids(&between)})
}

/// A04 bulk write through the alias.
async fn a04(db: &Db) -> Value {
    let n = Article::filter(Article::heading.eq("Delta"))
        .change()
        .set(Article::blurb, "changed")
        .no_touch()
        .update_all(db)
        .await
        .unwrap();
    let after = Article::find(Id::new(4), db).await.unwrap();
    json!({"updated": n, "row": row(&after)})
}

/// A05 `has_attribute?`, the alias list.
async fn a05(_db: &Db) -> Value {
    json!({"heading": Article::has_attribute("heading"), "title": Article::has_attribute("title"), "nope": Article::has_attribute("nope")})
}

/// A06 errors are keyed by the column the rule is on (Rails keys by the name the rule was written
/// with, so the Ruby side writes the rule on the column too).
async fn a06(db: &Db) -> Value {
    let e = Article::new()
        .set(Article::heading, "")
        .create(db)
        .await
        .unwrap_err();
    let on_title = match &e {
        Error::Validation(v) => v.on(Article::title).len(),
        _ => 0,
    };
    let long = Article::new()
        .set(Article::heading, "way too long a heading")
        .create(db)
        .await
        .unwrap_err();
    let full = match &long {
        Error::Validation(v) => v.full_messages(),
        _ => vec![],
    };
    json!({"on_title": on_title, "full_messages": full})
}

/// A07 dirty tracking through the alias: the same column, so the same answers.
async fn a07(db: &Db) -> Value {
    let a = Article::find(Id::new(1), db).await.unwrap();
    let ch = a.clone().change().set(Article::heading, "Bye");
    let before = ch.will_save_change_to(Article::heading);
    let was = ch.attribute_was(Article::heading);
    let change = ch.attribute_change(Article::heading);
    let title_changed = ch.will_save_change_to(Article::title);
    let same = a
        .clone()
        .change()
        .set(Article::heading, "Alpha")
        .has_changes_to_save();
    let saved = a
        .change()
        .set(Article::heading, "Bye")
        .update_saved(db)
        .await
        .unwrap();
    json!({"changed": before, "was": was, "change": change, "title_changed": title_changed, "same_value": same,
           "saved": saved.saved_change_to(Article::heading), "saved_flag": saved.has_saved_changes(),
           "before_last_save": saved.attribute_before_last_save(Article::heading)})
}

/// A08 serialization carries the columns, not the alias names.
async fn a08(db: &Db) -> Value {
    let a = Article::find(Id::new(2), db).await.unwrap();
    let all = loco_orm::Serializable::new(&a).to_json().unwrap();
    let only = loco_orm::Serializable::new(&a)
        .only(Article::heading)
        .to_json()
        .unwrap();
    json!({"all": serde_json::from_str::<Value>(&all).unwrap(), "only_alias": serde_json::from_str::<Value>(&only).unwrap()})
}
