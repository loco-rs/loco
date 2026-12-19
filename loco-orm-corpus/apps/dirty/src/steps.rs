//! Dirty steps DY01..DY15. Every step is portable. The SQL column lists come from the statement hook.

use std::future::Future;
use std::pin::Pin;
use std::sync::Mutex;

use loco_orm::prelude::*;
use rust_decimal::Decimal;
use serde_json::{json, Value};

use crate::schema::Gadget;

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

pub const ALL: &[(&str, Step)] = &[
    ("DY01", |db| Box::pin(dy01(db))),
    ("DY02", |db| Box::pin(dy02(db))),
    ("DY03", |db| Box::pin(dy03(db))),
    ("DY04", |db| Box::pin(dy04(db))),
    ("DY05", |db| Box::pin(dy05(db))),
    ("DY06", |db| Box::pin(dy06(db))),
    ("DY07", |db| Box::pin(dy07(db))),
    ("DY08", |db| Box::pin(dy08(db))),
    ("DY09", |db| Box::pin(dy09(db))),
    ("DY10", |db| Box::pin(dy10(db))),
    ("DY11", |db| Box::pin(dy11(db))),
    ("DY12", |db| Box::pin(dy12(db))),
    ("DY13", |db| Box::pin(dy13(db))),
    ("DY14", |db| Box::pin(dy14(db))),
    ("DY15", |db| Box::pin(dy15(db))),
];

static SQL: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// Record every INSERT and UPDATE the pool runs.
pub fn install(db: &Db) {
    db.on_statement(|e| {
        let sql = e.sql();
        if sql.starts_with("UPDATE ") || sql.starts_with("INSERT ") {
            SQL.lock().unwrap().push(sql.to_owned());
        }
    });
}

/// The column names an INSERT lists or an UPDATE sets, in order.
fn columns(sql: &str) -> Value {
    if let Some(rest) = sql.strip_prefix("INSERT INTO ") {
        let open = rest.find('(').unwrap_or(0) + 1;
        let close = rest.find(") VALUES").unwrap_or(rest.len());
        let names: Vec<String> = rest[open..close]
            .split(',')
            .map(|c| c.trim().trim_matches('"').to_owned())
            .collect();
        return json!({"insert": names});
    }
    let mut names = Vec::new();
    let mut from = 0;
    while let Some(at) = ["SET \"", ", \""]
        .iter()
        .filter_map(|p| sql[from..].find(p).map(|i| (i, p.len())))
        .min()
    {
        let start = from + at.0 + at.1;
        let Some(end) = sql[start..].find('"') else {
            break;
        };
        let name = &sql[start..start + end];
        if sql[start + end..].starts_with("\" = ") {
            names.push(name.to_owned());
        }
        from = start + end;
    }
    json!({"update": names})
}

/// The statements since the last call, as column lists.
fn take() -> Value {
    let all: Vec<String> = std::mem::take(&mut *SQL.lock().unwrap());
    json!(all.iter().map(|s| columns(s)).collect::<Vec<_>>())
}

async fn gadget<E: loco_orm::Executor>(db: &E, id: i64) -> Gadget {
    Gadget::find(Id::<Gadget>::new(id), db).await.unwrap()
}

fn names<M: loco_orm::Model>(cols: &[loco_orm::write::dirty::ColumnRef<M>]) -> Vec<&'static str> {
    cols.iter().map(|c| c.name()).collect()
}

fn dec(s: &str) -> Decimal {
    s.parse().unwrap()
}

/// DY01: assign.
async fn dy01(db: &Db) -> Value {
    let g = gadget(db, 1).await;
    let c = g
        .clone()
        .change()
        .set(Gadget::name, Some("rooster".to_owned()))
        .set(Gadget::legs, 2)
        .set(Gadget::color, "red");
    json!({"changed": names(&c.changed()), "has_changes_to_save": c.has_changes_to_save(),
           "will_name": c.will_save_change_to(Gadget::name), "will_legs": c.will_save_change_to(Gadget::legs),
           "name_was": c.attribute_was(Gadget::name),
           "name_change": c.attribute_change(Gadget::name).map(|(a, b)| json!([a, b])),
           "legs_change": c.attribute_change(Gadget::legs).map(|(a, b)| json!([a, b]))})
}

/// DY02: assign and give the original back.
async fn dy02(db: &Db) -> Value {
    let g = gadget(db, 1).await;
    let c = g
        .clone()
        .change()
        .set(Gadget::name, Some("x".to_owned()))
        .set(Gadget::name, g.name.clone());
    let d = g
        .clone()
        .change()
        .set(Gadget::legs, 3)
        .set(Gadget::color, "blue")
        .set(Gadget::legs, g.legs);
    json!({"name_back": c.has_changes_to_save(), "name_changed": names(&c.changed()), "legs_back": names(&d.changed())})
}

/// DY03: the UPDATE column list of a partial update.
async fn dy03(db: &Db) -> Value {
    let g = gadget(db, 1).await;
    take();
    g.clone()
        .change()
        .set(Gadget::legs, 4)
        .set(Gadget::name, Some("hen2".to_owned()))
        .update(db)
        .await
        .unwrap();
    let partial = take();
    gadget(db, 1)
        .await
        .change()
        .set(Gadget::legs, 4)
        .update(db)
        .await
        .unwrap();
    let none = take();
    json!({"partial": partial, "same_value": none})
}

/// DY04: saved changes.
async fn dy04(db: &Db) -> Value {
    let g = gadget(db, 1).await;
    let saved = g
        .change()
        .set(Gadget::color, "red")
        .set(Gadget::price, dec("2.50"))
        .update_saved(db)
        .await
        .unwrap();
    let again = (*saved)
        .clone()
        .change()
        .set(Gadget::color, "red")
        .update_saved(db)
        .await
        .unwrap();
    json!({"saved": saved.has_saved_changes(), "color": saved.saved_change_to_attribute(Gadget::color),
           "color_change": saved.saved_change_to(Gadget::color),
           "price_change": saved.saved_change_to(Gadget::price).map(|(a, b)| json!([a.map(|d| format!("{:.2}", d)), b.map(|d| format!("{:.2}", d))])),
           "color_before": saved.attribute_before_last_save(Gadget::color),
           "names": saved.saved_changes().iter().map(|c| c.column().name()).collect::<Vec<_>>(),
           "second_save_has_changes": again.has_saved_changes()})
}

/// DY05: restore.
async fn dy05(db: &Db) -> Value {
    let g = gadget(db, 2).await;
    let c = g
        .clone()
        .change()
        .set(Gadget::color, "pink")
        .set(Gadget::legs, 8)
        .set(Gadget::price, dec("9.00"));
    let one = c.clone().restore(Gadget::color);
    let all = c.clone().restore_all();
    json!({"before": names(&c.changed()), "restore_color": names(&one.changed()), "restore_all": all.has_changes_to_save()})
}

/// DY06: reload.
async fn dy06(db: &Db) -> Value {
    let g = gadget(db, 2).await;
    let c = g.clone().change().set(Gadget::color, "pink");
    let was = c.has_changes_to_save();
    let fresh = gadget(db, 2).await;
    json!({"dirty": was, "after_reload": fresh.change().has_changes_to_save(), "color": gadget(db, 2).await.color})
}

/// DY07: decimal.
async fn dy07(db: &Db) -> Value {
    let g = gadget(db, 1).await;
    let same = g.clone().change().set(Gadget::price, g.price);
    let spelled = g.clone().change().set(Gadget::price, dec("2.500"));
    let other = g.clone().change().set(Gadget::price, dec("2.51"));
    json!({"same": same.has_changes_to_save(), "same_value_other_scale": spelled.has_changes_to_save(), "other": other.has_changes_to_save(), "price": format!("{:.2}", g.price)})
}

/// DY08: JSON in place.
async fn dy08(db: &Db) -> Value {
    let g = gadget(db, 3).await;
    let mut tags = g.tags.clone().unwrap();
    tags.0.as_array_mut().unwrap().push(json!(3));
    let c = g.clone().change().set(Gadget::tags, Some(tags));
    let same = g.clone().change().set(Gadget::tags, g.tags.clone());
    json!({"in_place": c.has_changes_to_save(), "will_tags": c.will_save_change_to(Gadget::tags), "same": same.has_changes_to_save()})
}

/// DY09: touch.
async fn dy09(db: &Db) -> Value {
    take();
    let g = gadget(db, 2).await;
    g.touch(db).await.unwrap();
    json!(take())
}

/// DY10: update_columns.
async fn dy10(db: &Db) -> Value {
    take();
    Gadget::filter(Gadget::id.eq(Id::<Gadget>::new(2)))
        .change()
        .set(Gadget::color, "teal")
        .update_all(db)
        .await
        .unwrap();
    json!(take())
}

/// DY11: update_all.
async fn dy11(db: &Db) -> Value {
    take();
    Gadget::filter(Gadget::id.eq(Id::<Gadget>::new(3)))
        .change()
        .set(Gadget::legs, 6)
        .set(Gadget::active, false)
        .update_all(db)
        .await
        .unwrap();
    json!(take())
}

/// DY12: create.
async fn dy12(db: &Db) -> Value {
    take();
    let saved = Gadget::new()
        .set(Gadget::name, Some("new".to_owned()))
        .set(Gadget::color, "white")
        .set(Gadget::legs, 1)
        .set(Gadget::price, dec("3.00"))
        .set(Gadget::active, true)
        .create_saved(db)
        .await
        .unwrap();
    let insert = take();
    let mut keys: Vec<&str> = saved
        .saved_changes()
        .iter()
        .map(|c| c.column().name())
        .collect();
    keys.sort_unstable();
    json!({"insert": insert, "saved_change_keys": keys, "has_saved_changes": saved.has_saved_changes()})
}

/// DY13: a rolled-back transaction.
async fn dy13(db: &Db) -> Value {
    let before = gadget(db, 1).await.color;
    let r: Result<(), Error> = db
        .transaction(async |tx| {
            gadget(tx, 1)
                .await
                .change()
                .set(Gadget::color, "rolled")
                .update(tx)
                .await?;
            Err(Error::NotFound {
                model: "rollback",
                lookup: None,
            })
        })
        .await;
    json!({"before": before, "rolled_back": r.is_err(), "after": gadget(db, 1).await.color})
}

/// DY14: dates and booleans.
async fn dy14(db: &Db) -> Value {
    let g = gadget(db, 1).await;
    let same_date = g.clone().change().set(Gadget::born, g.born);
    let other_date = g
        .clone()
        .change()
        .set(Gadget::born, Some("2020-05-02".parse().unwrap()));
    let same_bool = g.clone().change().set(Gadget::active, g.active);
    let flip = g.clone().change().set(Gadget::active, !g.active);
    json!({"same_date": same_date.has_changes_to_save(), "other_date": other_date.has_changes_to_save(),
           "same_bool": same_bool.has_changes_to_save(), "flipped": flip.has_changes_to_save()})
}

/// DY15: the table.
async fn dy15(db: &Db) -> Value {
    let all = Gadget::query().order(Gadget::id).all(db).await.unwrap();
    json!(all
        .iter()
        .map(
            |g| json!({"id": g.id.into_inner(), "name": g.name, "color": g.color, "legs": g.legs,
        "price": format!("{:.2}", g.price), "active": g.active})
        )
        .collect::<Vec<_>>())
}
