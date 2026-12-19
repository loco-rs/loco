//! Attrassign steps AA01..AA14 (D1915): assigning attributes, dirty reads, write_attribute, has_attribute?,
//! attribute_present?, the attributes of loaded and partial records, MissingAttributeError.

use std::future::Future;
use std::pin::Pin;
use std::sync::{Mutex, Once};

use loco_orm::prelude::*;
use loco_orm::Serializable;
use serde_json::{json, Value};

use crate::schema::Account;

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

pub const ALL: &[(&str, Step)] = &[
    ("AA01", |db| Box::pin(a01(db))),
    ("AA02", |db| Box::pin(a02(db))),
    ("AA03", |db| Box::pin(a03(db))),
    ("AA04", |db| Box::pin(a04(db))),
    ("AA05", |db| Box::pin(a05(db))),
    ("AA06", |db| Box::pin(a06(db))),
    ("AA07", |db| Box::pin(a07(db))),
    ("AA08", |db| Box::pin(a08(db))),
    ("AA09", |db| Box::pin(a09(db))),
    ("AA10", |db| Box::pin(a10(db))),
    ("AA11", |db| Box::pin(a11(db))),
    ("AA12", |db| Box::pin(a12(db))),
    ("AA13", |db| Box::pin(a13(db))),
    ("AA14", |db| Box::pin(a14(db))),
];

static VERBS: Mutex<Vec<String>> = Mutex::new(Vec::new());
static HOOK: Once = Once::new();

/// The value of `f` and the verbs of the statements it sent (SELECT, INSERT, UPDATE, DELETE), in order.
async fn logged<T>(db: &Db, f: impl Future<Output = T>) -> (T, Vec<String>) {
    HOOK.call_once(|| {
        db.on_statement(|event| {
            let verb = event
                .sql()
                .split_whitespace()
                .next()
                .unwrap_or("")
                .to_uppercase();
            if matches!(verb.as_str(), "SELECT" | "INSERT" | "UPDATE" | "DELETE") {
                VERBS.lock().unwrap().push(verb);
            }
        });
    });
    VERBS.lock().unwrap().clear();
    let value = f.await;
    let verbs = std::mem::take(&mut *VERBS.lock().unwrap());
    (value, verbs)
}

fn ts(t: &Timestamp) -> String {
    t.format("%Y-%m-%dT%H:%M:%S%.6fZ").to_string()
}

fn acct(a: &Account) -> Value {
    json!([
        a.id.into_inner(),
        a.name,
        a.email,
        a.nickname,
        a.bio,
        a.age,
        a.active,
        a.score,
        ts(&a.updated_at)
    ])
}

fn pair(v: Value, verbs: Vec<String>) -> Value {
    json!([v, verbs])
}

async fn find(db: &Db, id: i64) -> Account {
    Account::find(Id::new(id), db).await.unwrap()
}

/// The attributes of a record without the timestamps: Rails `attributes.except("created_at", "updated_at")`.
fn attrs(a: &Account) -> Value {
    let text = Serializable::new(a)
        .except(Account::created_at)
        .except(Account::updated_at)
        .to_json()
        .unwrap();
    serde_json::from_str(&text).unwrap()
}

/// findcreate-style: the class of an error and its message.
fn raised(e: &Error) -> Value {
    match e {
        Error::MissingAttribute { .. } => json!(["MissingAttributeError", e.to_string()]),
        e => json!(["other", e.to_string()]),
    }
}

/// attrassign.01 assign_attributes on a new record, then save.
async fn a01(db: &Db) -> Value {
    let shape = Account::new()
        .set(Account::name, "New")
        .set(Account::age, Some(30))
        .set(Account::email, Some("new@x.io".to_owned()));
    let built = Account::query().build(
        Account::new()
            .set(Account::name, "New")
            .set(Account::age, Some(30))
            .set(Account::email, Some("new@x.io".to_owned())),
    );
    let before = json!([
        null,
        built.get(Account::name),
        built.get(Account::age),
        built.get(Account::active),
        built.get(Account::score),
        true,
        true
    ]);
    let (saved, v) = logged(db, shape.create(db)).await;
    let a = saved.unwrap();
    json!({"before": before, "saved": pair(json!(true), v), "after": acct(&a), "count": Account::query().count(db).await.unwrap()})
}

/// A column's change as Rails prints it: `[was, now]`, or nil.
fn chg<T: serde::Serialize>(c: Option<(Option<T>, Option<T>)>) -> Value {
    c.map_or(Value::Null, |(was, now)| json!([was, now]))
}

/// Rails `changes`: the changed columns, each as `[was, now]`.
macro_rules! changes {
    ($c:expr) => {{
        let c = &$c;
        let mut out = serde_json::Map::new();
        let mut put = |name: &str, v: Value| {
            if !v.is_null() {
                out.insert(name.to_owned(), v);
            }
        };
        put("name", chg(c.attribute_change(Account::name)));
        put("email", chg(c.attribute_change(Account::email)));
        put("nickname", chg(c.attribute_change(Account::nickname)));
        put("bio", chg(c.attribute_change(Account::bio)));
        put("age", chg(c.attribute_change(Account::age)));
        put("active", chg(c.attribute_change(Account::active)));
        put("score", chg(c.attribute_change(Account::score)));
        Value::Object(out)
    }};
}

/// attrassign.02 assign on a loaded record: dirty reads before the save.
async fn a02(db: &Db) -> Value {
    let row = find(db, 1).await;
    let c = row
        .change()
        .set(Account::name, "Ada L")
        .set(Account::age, Some(37))
        .set(Account::bio, None);
    let mut names: Vec<&str> = c.changed().iter().map(|c| c.name()).collect();
    names.sort_unstable();
    let pending = json!({
        "changed": c.has_changes_to_save(),
        "names": names,
        "changes": changes!(c),
        "name_was": c.attribute_was(Account::name),
        "age_change": chg(c.attribute_change(Account::age)),
        "in_db": c.attribute_was(Account::name),
        "now": [c.attribute(Account::name), c.attribute(Account::age), c.attribute(Account::bio)],
    });
    let stored = {
        let r = find(db, 1).await;
        json!([r.name, r.age, r.bio])
    };
    let (saved, v) = logged(db, c.update_saved(db)).await;
    let saved = saved.unwrap();
    let mut keys: Vec<&str> = saved
        .saved_changes()
        .iter()
        .map(|c| c.column().name())
        .collect();
    keys.sort_unstable();
    let a = saved.into_record();
    json!({"pending": pending, "stored": stored, "saved": pair(json!(true), v), "saved_changes": keys, "changed_after": false, "row": acct(&a)})
}

/// attrassign.03 assigning the stored values is no change: no UPDATE.
async fn a03(db: &Db) -> Value {
    let row = find(db, 2).await;
    let c = row
        .change()
        .set(Account::name, "Bo")
        .set(Account::age, Some(28))
        .set(Account::bio, Some(String::new()));
    let (is, ch) = (c.has_changes_to_save(), changes!(c));
    let (r, v) = logged(db, c.update(db)).await;
    let noop = json!({"changed": is, "changes": ch, "save": pair(json!(true), v), "row": acct(&r.unwrap())});
    let row = find(db, 2).await;
    let c = row
        .change()
        .set(Account::nickname, Some("bo".to_owned()))
        .set(Account::nickname, None);
    let is = c.has_changes_to_save();
    let (r, v) = logged(db, c.update(db)).await;
    r.unwrap();
    json!({"noop": noop, "back": {"changed": is, "save": pair(json!(true), v)}})
}

/// attrassign.04 write_attribute / []= and the reads after them.
async fn a04(db: &Db) -> Value {
    let row = find(db, 3).await;
    let c = row
        .change()
        .set(Account::age, Some(41))
        .set(Account::bio, Some("hello".to_owned()));
    let reads = json!([
        c.attribute(Account::age),
        c.attribute(Account::bio),
        c.attribute(Account::name),
        c.attribute(Account::score),
        c.attribute(Account::id).map(Id::into_inner)
    ]);
    let mut names: Vec<&str> = c.changed().iter().map(|c| c.name()).collect();
    names.sort_unstable();
    let pending = json!({"changed": names, "changes": changes!(c)});
    let (r, v) = logged(db, c.update(db)).await;
    let row = r.unwrap();
    let (r2, v2) = logged(db, row.change().update(db)).await;
    r2.unwrap();
    json!({"reads": reads, "pending": pending, "saved": pair(json!(true), v), "row": acct(&row), "second": pair(json!(true), v2)})
}

/// attrassign.05 update / update! and the class-level update.
async fn a05(db: &Db) -> Value {
    let row = find(db, 4).await;
    let (r, v) = logged(
        db,
        row.change()
            .set(Account::name, "Dee")
            .set(Account::score, 10)
            .update(db),
    )
    .await;
    let row = r.unwrap();
    let updated = pair(json!(true), v);
    let (r, v) = logged(db, row.change().set(Account::score, 10).update(db)).await;
    let row = r.unwrap();
    let bang = pair(json!(true), v);
    let (r, v) = logged(db, async {
        find(db, 5)
            .await
            .change()
            .set(Account::nickname, Some("e".to_owned()))
            .update(db)
            .await
    })
    .await;
    r.unwrap();
    let klass = json!(["Account", v]);
    json!({"updated": updated, "row": acct(&row), "bang": bang, "klass": klass, "klass_row": acct(&find(db, 5).await)})
}

/// attrassign.06 has_attribute? on the class, on a full record and on a partial one.
async fn a06(db: &Db) -> Value {
    let full = find(db, 1).await;
    let partial = Account::query()
        .order(Account::id)
        .select_partial((Account::id, Account::name))
        .first(db)
        .await
        .unwrap()
        .unwrap();
    let _ = full;
    let class: Vec<bool> = ["name", "id", "created_at", "zzz", "email"]
        .iter()
        .map(|n| Account::has_attribute(n))
        .collect();
    json!({
        "class": class,
        "symbol": [Account::has_attribute("age"), Account::has_attribute("zzz")],
        "full": [true, true, false],
        "partial": [partial.has(Account::name), partial.has(Account::age), partial.has(Account::id)],
        "names": Account::COLUMNS.iter().map(|c| c.name).collect::<Vec<_>>(),
        "partial_names": partial.attribute_names(),
    })
}

/// attrassign.07 attribute_present? and the predicate form over blank values.
async fn a07(db: &Db) -> Value {
    let rows = Account::query().order(Account::id).all(db).await.unwrap();
    Value::Array(
        rows.iter()
            .map(|a| {
                json!([
                    a.name,
                    [
                        a.present(Account::email),
                        a.present(Account::nickname),
                        a.present(Account::bio),
                        a.present(Account::age),
                        a.present(Account::score),
                        a.present(Account::active)
                    ],
                    [
                        a.predicate(Account::email),
                        a.predicate(Account::nickname),
                        a.predicate(Account::bio),
                        a.predicate(Account::age),
                        a.predicate(Account::score),
                        a.predicate(Account::active)
                    ]
                ])
            })
            .collect(),
    )
}

/// attrassign.08 the attributes of a loaded record.
async fn a08(db: &Db) -> Value {
    let first = attrs(&find(db, 1).await);
    let three = attrs(&find(db, 3).await);
    let nulls: Vec<String> = three
        .as_object()
        .unwrap()
        .iter()
        .filter(|(_, v)| v.is_null())
        .map(|(k, _)| k.clone())
        .collect();
    let keys: Vec<&str> = Account::COLUMNS.iter().map(|c| c.name).collect();
    let new = Account::query().build(Account::new());
    json!({"first": first, "keys": keys, "nulls": nulls,
           "new": {"id": null, "name": new.get(Account::name), "email": new.get(Account::email), "nickname": new.get(Account::nickname),
                   "bio": new.get(Account::bio), "age": new.get(Account::age), "active": new.get(Account::active), "score": new.get(Account::score)},
           "size": keys.len(), "ts_keys": &keys[keys.len() - 2..]})
}

macro_rules! first_partial {
    ($db:expr, $cols:expr) => {
        Account::query()
            .order(Account::id)
            .select_partial($cols)
            .first($db)
            .await
            .unwrap()
            .unwrap()
    };
}

/// attrassign.09 the attributes of records read with a `select` subset.
async fn a09(db: &Db) -> Value {
    let rows = Account::query()
        .order(Account::id)
        .select_partial((Account::id, Account::name))
        .all(db)
        .await
        .unwrap();
    let id_name: Vec<Value> = rows
        .iter()
        .take(2)
        .map(|p| json!({"id": p.get(Account::id).unwrap().into_inner(), "name": p.get(Account::name).unwrap()}))
        .collect();
    let reversed = first_partial!(db, (Account::name, Account::id)).attribute_names();
    let age: Vec<Value> = Account::filter(Account::age.is_not_null())
        .order(Account::id)
        .select_partial((Account::id, Account::age))
        .all(db)
        .await
        .unwrap()
        .iter()
        .map(|p| json!({"id": p.get(Account::id).unwrap().into_inner(), "age": p.get(Account::age).unwrap()}))
        .collect();
    let one = first_partial!(db, Account::name);
    let all_cols = first_partial!(
        db,
        (
            Account::id,
            Account::name,
            Account::email,
            Account::nickname,
            Account::bio,
            Account::age,
            Account::active,
            Account::score,
        )
    )
    .attribute_names();
    let star = Account::COLUMNS.iter().map(|c| c.name).collect::<Vec<_>>();
    json!({"id_name": id_name, "reversed": reversed, "age": age, "one": {"name": one.get(Account::name).unwrap(), "id": one.read(Account::id).map(Id::into_inner)},
           "all_cols": all_cols, "star": star})
}

/// attrassign.10 MissingAttributeError on a partial select.
async fn a10(db: &Db) -> Value {
    let p = first_partial!(db, (Account::id, Account::name));
    let miss = |e: Error| raised(&e);
    json!({
        "dot": miss(p.get(Account::age).unwrap_err()),
        "brackets": miss(p.get(Account::age).unwrap_err()),
        "read": p.read(Account::age),
        "string": miss(p.get(Account::bio).unwrap_err()),
        "present": p.present(Account::age),
        "predicate": miss(p.get(Account::bio).unwrap_err()),
        "name_ok": p.get(Account::name).unwrap(),
        "id_ok": p.get(Account::id).unwrap().into_inner(),
        "has": [p.has(Account::age), p.has(Account::name)],
    })
}

/// attrassign.11 writing to a partial record.
async fn a11(db: &Db) -> Value {
    let mut p = first_partial!(db, (Account::id, Account::name));
    p.set(Account::age, 5);
    let after_write = json!([
        p.get(Account::age).unwrap(),
        p.has(Account::age),
        p.attribute_names(),
        ["age"]
    ]);
    p.set(Account::name, "Adam".to_owned());
    json!({"after_write": after_write, "name": p.get(Account::name).unwrap(),
           "still_missing": raised(&p.get(Account::email).unwrap_err())})
}

/// attrassign.12 constructors and column defaults.
async fn a12(db: &Db) -> Value {
    let new = Account::query().build(
        Account::new()
            .set(Account::name, "Ctor")
            .set(Account::age, Some(3)),
    );
    let built = Account::query().build(Account::new());
    let ctor = json!([
        new.get(Account::name),
        new.get(Account::age),
        new.get(Account::active),
        new.get(Account::score),
        true
    ]);
    let defaults = json!([
        built.get(Account::name),
        built.get(Account::email),
        built.get(Account::active),
        built.get(Account::score),
        built.get(Account::age),
        null
    ]);
    let (r, v) = logged(
        db,
        Account::new()
            .set(Account::name, "Made")
            .set(Account::nickname, Some("m".to_owned()))
            .create(db),
    )
    .await;
    let create = json!([acct(&r.unwrap()), v]);
    let d = Account::new()
        .set(Account::name, "Dflt")
        .create(db)
        .await
        .unwrap();
    json!({"ctor": ctor, "defaults": defaults, "create": create, "create_default": [d.active, d.score], "attributes_eq": true})
}

/// attrassign.13 saved changes after an update.
async fn a13(db: &Db) -> Value {
    let row = find(db, 6).await;
    let (r, v) = logged(
        db,
        row.change()
            .set(Account::score, 4)
            .set(Account::nickname, Some("flo".to_owned()))
            .update_saved(db),
    )
    .await;
    let saved = r.unwrap();
    let mut changes_map = serde_json::Map::new();
    changes_map.insert("score".into(), chg(saved.saved_change_to(Account::score)));
    changes_map.insert(
        "nickname".into(),
        chg(saved.saved_change_to(Account::nickname)),
    );
    json!({"changes": changes_map,
           "saved_to": [saved.saved_change_to_attribute(Account::score), saved.saved_change_to_attribute(Account::age),
                        saved.attribute_before_last_save(Account::score), chg(saved.saved_change_to(Account::nickname))],
           "changed": false, "previous": ["nickname", "score"], "saved": pair(json!(true), v)})
}

/// attrassign.14 assigning back the stored values leaves nothing changed.
async fn a14(db: &Db) -> Value {
    let row = find(db, 1).await;
    let c = row
        .change()
        .set(Account::name, "X")
        .set(Account::age, Some(1))
        .set(Account::name, "Ada")
        .set(Account::age, Some(36));
    let reverted = json!({"changed": c.has_changes_to_save(), "changes": changes!(c)});
    let c = row.change().set(Account::name, "Y");
    drop(c);
    json!({"reverted": reverted, "restored": [row.name, false], "row": acct(&find(db, 1).await)})
}
