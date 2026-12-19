//! Workload steps. Each returns the JSON `value` the SPEC defines.

use std::future::Future;
use std::pin::Pin;
use std::sync::{Mutex, Once};

use loco_orm::prelude::*;
use serde_json::{json, Value};

use crate::schema::*;

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

pub const ALL: &[(&str, Step)] = &[
    ("Y01", |db| Box::pin(y01(db))),
    ("Y02", |db| Box::pin(y02(db))),
    ("Y03", |db| Box::pin(y03(db))),
    ("Y04", |db| Box::pin(y04(db))),
    ("Y05", |db| Box::pin(y05(db))),
];

static SQL: Mutex<Vec<String>> = Mutex::new(Vec::new());
static HOOK: Once = Once::new();

fn watch(db: &Db) {
    HOOK.call_once(|| {
        db.on_statement(|e| {
            let sql = e.sql();
            if sql.starts_with("UPDATE ") || sql.starts_with("INSERT ") {
                SQL.lock().unwrap().push(sql.to_owned());
            }
        });
    });
    SQL.lock().unwrap().clear();
}

/// The column names an INSERT lists or an UPDATE sets, in order.
fn columns(sql: &str) -> Vec<String> {
    if let Some(rest) = sql.strip_prefix("INSERT INTO ") {
        let open = rest.find('(').unwrap_or(0) + 1;
        let close = rest.find(") VALUES").unwrap_or(rest.len());
        return rest[open..close]
            .split(',')
            .map(|c| c.trim().trim_matches('"').to_owned())
            .collect();
    }
    let set = sql.split(" SET ").nth(1).unwrap_or("");
    let set = set.split(" WHERE ").next().unwrap_or("");
    set.split(", ")
        .filter_map(|part| part.split(" = ").next())
        .map(|c| c.trim().trim_matches('"').to_owned())
        .collect()
}

/// `(statements, columns of the first)` since `watch`.
fn written() -> (usize, Option<Vec<String>>) {
    let all = std::mem::take(&mut *SQL.lock().unwrap());
    (all.len(), all.first().map(|s| columns(s)))
}

fn names<M: loco_orm::Model>(cols: &[loco_orm::write::dirty::ColumnRef<M>]) -> Vec<&'static str> {
    cols.iter().map(|c| c.name()).collect()
}

async fn doc(db: &Db, id: i64) -> Doc {
    Doc::find(Id::<Doc>::new(id), db).await.unwrap()
}

/// Y01 `title_will_change!` then save.
async fn y01(db: &Db) -> Value {
    watch(db);
    let d = doc(db, 1).await;
    let c = d.change().will_change(Doc::title);
    let changed = names(&c.changed());
    let saved = c.update_saved(db).await.unwrap();
    let (writes, cols) = written();
    json!({"changed": changed, "writes": writes, "columns": cols,
           "after": names(&(*saved).clone().change().changed())})
}

/// Y02 `clear_attribute_changes([:title])`.
async fn y02(db: &Db) -> Value {
    watch(db);
    let d = doc(db, 1).await;
    let c = d
        .change()
        .set(Doc::title, "changed")
        .clear_change(Doc::title);
    let title = c.attribute(Doc::title);
    let changed = c.has_changes_to_save();
    c.update(db).await.unwrap();
    let (writes, cols) = written();
    json!({"title": title, "changed": changed, "writes": writes, "columns": cols,
           "stored": doc(db, 1).await.title})
}

/// Y03 saved_changes after create, update and a forced write.
async fn y03(db: &Db) -> Value {
    watch(db);
    let created = Doc::new()
        .set(Doc::title, "new")
        .set(Doc::body, "x")
        .set(Doc::qty, 5)
        .create(db)
        .await
        .unwrap();
    let (_, cols) = written();
    let on_create = {
        let mut m = serde_json::Map::new();
        for (name, old, new) in [
            ("title", Value::Null, json!("new")),
            ("body", Value::Null, json!("x")),
            ("qty", json!(0), json!(5)),
        ] {
            m.insert(name.to_owned(), json!([old, new]));
        }
        Value::Object(m)
    };
    let updated = created
        .change()
        .set(Doc::qty, 6)
        .update_saved(db)
        .await
        .unwrap();
    let on_update: Vec<Value> = updated
        .saved_changes()
        .iter()
        .map(|c| json!(c.column().name()))
        .collect();
    let forced = (*updated)
        .clone()
        .change()
        .will_change(Doc::body)
        .update_saved(db)
        .await
        .unwrap();
    let on_forced: Vec<Value> = forced
        .saved_changes()
        .iter()
        .map(|c| json!(c.column().name()))
        .collect();
    json!({"create_columns": cols, "on_create": on_create, "on_update": on_update, "on_forced": on_forced})
}

/// Y04 `restore_attributes`.
async fn y04(db: &Db) -> Value {
    let d = doc(db, 2).await;
    let c = d.change().set(Doc::title, "x").will_change(Doc::qty);
    let before = (
        names(&c.changed()),
        c.attribute(Doc::title),
        c.attribute(Doc::qty),
    );
    let one = c.clone().restore(Doc::title);
    let mid = (names(&one.changed()), one.attribute(Doc::title));
    let all = c.restore_all();
    json!({"before": [before.0, before.1, before.2], "mid": [mid.0, mid.1],
           "after": [names(&all.changed()), all.attribute(Doc::title), all.has_changes_to_save()]})
}

/// Y05 changes after a save are empty; a second save sends no statement.
async fn y05(db: &Db) -> Value {
    watch(db);
    let d = doc(db, 2).await;
    let saved = d.change().set(Doc::qty, 9).update_saved(db).await.unwrap();
    let after = (
        saved.saved_changes().len(),
        (*saved).clone().change().has_changes_to_save(),
    );
    written();
    (*saved).clone().change().update(db).await.unwrap();
    let (writes, _) = written();
    json!({"after": after, "second_save_writes": writes})
}
