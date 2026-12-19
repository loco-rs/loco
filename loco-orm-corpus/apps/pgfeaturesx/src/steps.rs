//! Workload steps. Each returns the JSON `value` the SPEC defines.

use std::future::Future;
use std::pin::Pin;

use loco_orm::migrate::reflect::Reflect;
use loco_orm::pg::{Citext, Ltree, LtreeOps};
use loco_orm::prelude::*;
use loco_orm::Dialect;
use serde_json::{json, Value};

use crate::schema::*;

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

pub const ALL: &[(&str, Step)] = &[
    ("F01", |db| Box::pin(f01(db))),
    ("F02", |db| Box::pin(f02(db))),
    ("F03", |db| Box::pin(f03(db))),
    ("F04", |db| Box::pin(f04(db))),
    ("F05", |db| Box::pin(f05(db))),
    ("F06", |db| Box::pin(f06(db))),
];

fn pg(db: &Db) -> bool {
    db.dialect() == Dialect::Postgres
}

fn na() -> Value {
    json!({"n_a": "sqlite"})
}

fn label<T>(r: &Result<T>) -> Value {
    match r {
        Ok(_) => Value::Null,
        Err(e) => json!(e.label()),
    }
}

/// F01 the partial unique index.
async fn f01(db: &Db) -> Value {
    let dup_active = Account::new().set(Account::email, "a@x").create(db).await;
    let dup_deleted = Account::new()
        .set(Account::email, "b@x")
        .set(Account::deleted, true)
        .create(db)
        .await;
    let revive = Account::find(3, db)
        .await
        .unwrap()
        .change()
        .set(Account::deleted, false)
        .update(db)
        .await;
    let rows: Vec<(String, bool)> = Account::query()
        .order(Account::id)
        .select((Account::email, Account::deleted))
        .all(db)
        .await
        .unwrap();
    json!({"dup_active": label(&dup_active), "dup_deleted": label(&dup_deleted), "revive": label(&revive),
           "rows": rows.into_iter().map(|(e, d)| json!([e, d])).collect::<Vec<_>>()})
}

/// F02 the expression unique index.
async fn f02(db: &Db) -> Value {
    let lower = Person::new().set(Person::email, "ann@x").create(db).await;
    let other = Person::new().set(Person::email, "Bob@x").create(db).await;
    json!({"lower": label(&lower), "other": label(&other)})
}

/// A key or predicate without spaces, parentheses, quotes and casts.
fn squash(text: &str) -> String {
    text.replace("::text", "")
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '=' || *c == '_')
        .collect::<String>()
        .to_lowercase()
}

/// F03 the indexes the reflection reports.
async fn f03(db: &Db) -> Value {
    let mut out = Vec::new();
    for table in ["accounts", "people"] {
        let mut idx: Vec<Value> = db
            .schema()
            .indexes(table)
            .await
            .unwrap()
            .into_iter()
            .filter(|i| i.name.starts_with("uniq_"))
            .map(|i| {
                let key: Vec<String> = i
                    .columns
                    .iter()
                    .chain(i.expressions.iter())
                    .map(|c| squash(c))
                    .collect();
                json!([i.name, i.unique, key, i.where_clause.map(|w| squash(&w))])
            })
            .collect();
        idx.sort_by_key(ToString::to_string);
        out.push(json!({table: idx}));
    }
    Value::Array(out)
}

/// F04 the deferrable foreign key.
async fn f04(db: &Db) -> Value {
    if !pg(db) {
        return na();
    }
    let ordered = db
        .transaction(async |tx| {
            Child::new().set(Child::parent_id, 7).create(tx).await?;
            Parent::new()
                .set(Parent::name, "late")
                .set(Parent::id, Id::new(7))
                .create(tx)
                .await?;
            Ok::<_, Error>(())
        })
        .await;
    let broken = db
        .transaction(async |tx| {
            Child::new().set(Child::parent_id, 99).create(tx).await?;
            Ok::<_, Error>(())
        })
        .await;
    let count = Child::query().count(db).await.unwrap();
    json!({"child_first": label(&ordered), "missing_parent": label(&broken), "children": count})
}

/// F05 citext.
async fn f05(db: &Db) -> Value {
    if !pg(db) {
        return na();
    }
    Label::new()
        .set(Label::name, Citext::new("abc"))
        .create(db)
        .await
        .unwrap();
    let dup = Label::new()
        .set(Label::name, Citext::new("ABC"))
        .create(db)
        .await;
    let found = Label::filter(Label::name.eq(Citext::new("ABC")))
        .all(db)
        .await
        .unwrap();
    json!({"dup": label(&dup), "found": found.iter().map(|l| l.name.0.clone()).collect::<Vec<_>>()})
}

/// F06 ltree.
async fn f06(db: &Db) -> Value {
    if !pg(db) {
        return na();
    }
    for p in ["top", "top.science", "top.science.astronomy", "top.hobbies"] {
        Node::new()
            .set(Node::path, Ltree::parse(p).unwrap())
            .create(db)
            .await
            .unwrap();
    }
    let ids = |rows: Vec<Node>| {
        rows.into_iter()
            .map(|n| n.path.as_str().to_owned())
            .collect::<Vec<_>>()
    };
    let under = Node::filter(Node::path.descendant_of(Ltree::parse("top.science").unwrap()))
        .order(Node::id)
        .all(db)
        .await
        .unwrap();
    let above =
        Node::filter(Node::path.ancestor_of(Ltree::parse("top.science.astronomy").unwrap()))
            .order(Node::id)
            .all(db)
            .await
            .unwrap();
    json!({"descendants": ids(under), "ancestors": ids(above)})
}
