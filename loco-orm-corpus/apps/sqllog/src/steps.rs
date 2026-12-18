//! Workload steps for the `sqllog` app: the SQL log line, how binds render, and the payload fields
//! of a statement event (Rails `sql.active_record`), through `Db::on_statement`.

use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, Once};

use loco_orm::prelude::*;
use serde_json::{json, Value};

use crate::schema::{Item, ItemTags};

pub static PG: AtomicBool = AtomicBool::new(false);
pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

pub const ALL: &[(&str, Step)] = &[
    ("L01", |db| Box::pin(l01(db))),
    ("L02", |db| Box::pin(l02(db))),
    ("L03", |db| Box::pin(l03(db))),
    ("L04", |db| Box::pin(l04(db))),
    ("L05", |db| Box::pin(l05(db))),
    ("L06", |db| Box::pin(l06(db))),
];

#[derive(Clone)]
struct Seen {
    line: String,
    name: Option<String>,
    cached: bool,
    is_async: bool,
    row_count: Option<u64>,
    casted: Vec<Value>,
    binds: usize,
}

static SEEN: Mutex<Vec<Seen>> = Mutex::new(Vec::new());
static HOOK: Once = Once::new();

fn arm(db: &Db) {
    HOOK.call_once(|| {
        db.on_statement_with_cached(|event| {
            let Some(line) = event.log_line() else { return };
            SEEN.lock().unwrap().push(Seen {
                line,
                name: event.name(),
                cached: event.cached(),
                is_async: event.is_async(),
                row_count: event.rows_returned().or(event.rows_affected()),
                casted: event.type_casted_binds(),
                binds: event.binds().len(),
            });
        });
    });
    SEEN.lock().unwrap().clear();
}

/// The duration of a log line is masked: `Item Load (0.4ms)  SELECT` -> `Item Load (Xms)  SELECT`.
fn mask(line: &str) -> String {
    match (line.find(" ("), line.find("ms)")) {
        (Some(open), Some(close)) if close > open => {
            format!("{}(Xms){}", &line[..=open], &line[close + 3..])
        }
        _ => line.to_string(),
    }
}

/// Transaction control is not part of the comparison (Rails logs it as `TRANSACTION`).
/// The two forms D75 and `star-vs-columns` already accept: the select list is `"t".*`, and the
/// whole-row `RETURNING` of a write is Rails' (`RETURNING "id"` on an insert, none on an update).
fn rails_form(line: &str) -> String {
    // A bound array travels as text under a cast the driver needs; Rails sends the placeholder alone.
    let mut line = line.replace("(CAST($1 AS text[]))", "($1)");
    if let (Some(from), Some(select)) = (line.find(" FROM "), line.find("SELECT \"")) {
        if line[select..from].matches("\".\"").count() > 1
            && !line.contains("SELECT 1")
            && !line.contains("COUNT")
        {
            let table = line[select + 8..]
                .split('"')
                .next()
                .unwrap_or("")
                .to_string();
            if line[select..from].starts_with(&format!("SELECT \"{table}\".\""))
                && line[select..from].contains(&format!("\"{table}\".\""))
                && line[select..from].matches(&format!("\"{table}\"")).count()
                    == line[select..from].matches("\".\"").count()
            {
                line = format!("{}SELECT \"{table}\".*{}", &line[..select], &line[from..]);
            }
        }
    }
    if let Some(at) = line.find(" RETURNING ") {
        let end = line[at..].find("  [[").map_or(line.len(), |e| at + e);
        let insert = line.contains(" INSERT INTO ");
        let replacement = if insert { " RETURNING \"id\"" } else { "" };
        line = format!("{}{}{}", &line[..at], replacement, &line[end..]);
    }
    line
}

fn take_lines() -> Vec<String> {
    std::mem::take(&mut *SEEN.lock().unwrap())
        .into_iter()
        .filter(|s| {
            let sql = s.line.to_ascii_uppercase();
            !(sql.contains(" BEGIN")
                || sql.contains(" COMMIT")
                || sql.contains("SAVEPOINT")
                || sql.starts_with("BEGIN")
                || sql.starts_with("COMMIT"))
        })
        .map(|s| rails_form(&mask(&s.line)))
        .collect()
}

fn take_seen() -> Vec<Seen> {
    std::mem::take(&mut *SEEN.lock().unwrap())
}

fn pg() -> bool {
    PG.load(Ordering::Relaxed)
}

/// L01 reads: the log line of a find, a string bind, exists, count, pluck, an IN list, a miss.
async fn l01(db: &Db) -> Value {
    arm(db);
    let _ = Item::find(Id::new(1), db).await;
    let _ = Item::filter(Item::title.eq("alpha")).all(db).await;
    let _ = Item::filter(Item::title.eq("it's \"quoted\""))
        .exists(db)
        .await;
    let _ = Item::query().count(db).await;
    let _ = Item::query()
        .order(Item::id)
        .select(Item::title)
        .all(db)
        .await;
    let _ = Item::filter(Item::qty.in_list([1, 2])).all(db).await;
    let _ = Item::find(Id::new(99), db).await;
    json!(take_lines())
}

/// L02 writes: a create with every bind kind, a create with nils, an update, a destroy.
async fn l02(db: &Db) -> Value {
    arm(db);
    let day = chrono::NaiveDate::from_ymd_opt(2026, 3, 2).unwrap();
    let made = Item::new()
        .set(Item::title, "made")
        .set(Item::body, "text".to_string())
        .set(Item::data, vec![1u8, 2, 3])
        .set(Item::day, day)
        .set(Item::at, db.now())
        .set(Item::qty, 5)
        .set(Item::price, "1.50".parse::<Decimal>().unwrap())
        .set(Item::flag, true)
        .create(db)
        .await
        .unwrap();
    let _ = Item::new()
        .set(Item::title, "plain")
        .set(Item::at, db.now())
        .create(db)
        .await
        .unwrap();
    let _ = made
        .change()
        .set(Item::title, "renamed")
        .set(Item::qty, 6)
        .update(db)
        .await
        .unwrap();
    let _ = made.destroy(db).await;
    json!(take_lines())
}

/// L03 the payload of one statement: name, cached, async, row count (Rails `payload[:name]`,
/// `:cached`, `:async`, `:row_count`).
async fn l03(db: &Db) -> Value {
    arm(db);
    let _ = Item::filter(Item::qty.ge(0)).all(db).await;
    let loads: Vec<Value> = take_seen()
        .into_iter()
        .map(|s| json!({"name": s.name, "cached": s.cached, "async": s.is_async, "row_count": s.row_count}))
        .collect();
    let _ = Item::filter(Item::qty.ge(100))
        .change()
        .set(Item::flag, true)
        .update_all(db)
        .await;
    let writes: Vec<Value> = take_seen()
        .into_iter()
        .map(|s| json!({"name": s.name, "row_count": s.row_count}))
        .collect();
    json!({"load": loads, "update_all": writes})
}

/// L04 the query cache: a repeated read is logged as `CACHE ..` and flagged `cached`.
async fn l04(db: &Db) -> Value {
    arm(db);
    db.cached(async |db| {
        let _ = Item::find(Id::new(1), db).await;
        let _ = Item::find(Id::new(1), db).await;
    })
    .await;
    let seen = take_seen();
    json!({"lines": seen.iter().map(|s| rails_form(&mask(&s.line))).collect::<Vec<_>>(),
           "cached": seen.iter().map(|s| s.cached).collect::<Vec<_>>()})
}

/// L05 (PostgreSQL) an array bind in the log.
async fn l05(db: &Db) -> Value {
    if !pg() {
        return json!({"skipped": "postgres-only"});
    }
    arm(db);
    let _ = ItemTags::new()
        .set(ItemTags::tags, vec!["a".to_string(), "b c".to_string()])
        .create(db)
        .await;
    json!(take_lines())
}

/// L06 `binds` and `type_casted_binds` of the statements (Rails `payload[:binds]`,
/// `payload[:type_casted_binds]`): dates and times as strings, a decimal as text, NULL.
async fn l06(db: &Db) -> Value {
    arm(db);
    let day = chrono::NaiveDate::from_ymd_opt(2026, 3, 2).unwrap();
    let _ = Item::new()
        .set(Item::title, "cast")
        .set(Item::body, "b".to_string())
        .set(Item::day, day)
        .set(Item::at, db.now())
        .set(Item::qty, 2)
        .set(Item::price, "2.00".parse::<Decimal>().unwrap())
        .set(Item::flag, true)
        .create(db)
        .await
        .unwrap();
    let _ = Item::filter(Item::title.eq("cast")).all(db).await;
    json!(take_seen()
        .into_iter()
        .filter(|s| s.name.is_some())
        .map(|s| json!({"name": s.name, "binds": s.binds, "type_casted_binds": s.casted}))
        .collect::<Vec<_>>())
}
