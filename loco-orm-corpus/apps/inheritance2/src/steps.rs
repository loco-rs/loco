//! Workload steps. Each returns the JSON `value` the SPEC defines.

use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::AtomicBool;

use loco_orm::prelude::*;
use serde_json::{json, Value};

use crate::schema::{Boss, Employee, Kind, Note, Worker};

/// Unused: every step runs on both dialects. `main` records the dialect here.
pub static PG: AtomicBool = AtomicBool::new(false);
pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

pub const ALL: &[(&str, Step)] = &[
    ("I01", |db| Box::pin(i01(db))),
    ("I02", |db| Box::pin(i02(db))),
    ("I03", |db| Box::pin(i03(db))),
    ("I04", |db| Box::pin(i04(db))),
    ("I05", |db| Box::pin(i05(db))),
    ("I06", |db| Box::pin(i06(db))),
];

async fn stored(db: &Db) -> Vec<Value> {
    let rows: Vec<(i64, Option<String>, String)> = raw_rows(db).await;
    rows.into_iter().map(|(i, t, n)| json!([i, t, n])).collect()
}

async fn raw_rows(db: &Db) -> Vec<(i64, Option<String>, String)> {
    loco_orm::raw::query::<(i64, Option<String>, String)>(
        "SELECT id, type, name FROM staff ORDER BY id",
    )
    .all(db)
    .await
    .unwrap()
}

fn kind_name(k: &Option<Kind>) -> Value {
    match k {
        None => Value::Null,
        Some(Kind::Worker) => json!("Worker"),
        Some(Kind::Boss) => json!("Admin::Boss"),
        Some(Kind::Director) => json!("Admin::Director"),
    }
}

/// I01 reading through the base: the stored type and the class each row is.
async fn i01(db: &Db) -> Value {
    let rows = Employee::query()
        .order(Employee::id.asc())
        .all(db)
        .await
        .unwrap();
    json!(rows
        .iter()
        .map(|e| json!([e.id.into_inner(), kind_name(&e.r#type), e.name]))
        .collect::<Vec<_>>())
}

/// I02 counts through the base and each subclass (a subclass query includes its own subclasses).
async fn i02(db: &Db) -> Value {
    json!({
        "employees": Employee::query().count(db).await.unwrap(),
        "bosses": Boss::query().count(db).await.unwrap(),
        "workers": Worker::query().count(db).await.unwrap(),
    })
}

/// I03 create through the namespaced subclass: the stored type is the full name.
async fn i03(db: &Db) -> Value {
    Boss::new()
        .set(Boss::name, "barb")
        .set(Boss::level, 6)
        .create(db)
        .await
        .unwrap();
    json!(stored(db).await)
}

/// I04 `where(type:)` is exact, a subclass query includes the subclasses of the subclass.
async fn i04(db: &Db) -> Value {
    let exact: Vec<String> = Employee::filter(Employee::r#type.eq(Kind::Boss))
        .order(Employee::id.asc())
        .select(Employee::name)
        .all(db)
        .await
        .unwrap();
    let via_subclass: Vec<String> = Boss::query()
        .order(Boss::id.asc())
        .select(Boss::name)
        .all(db)
        .await
        .unwrap();
    json!({"where_type_boss": exact, "boss_query": via_subclass})
}

/// I05 `becomes!`: a worker becomes a boss and the stored type changes.
async fn i05(db: &Db) -> Value {
    let wanda = Worker::find(Id::<Worker>::new(2), db).await.unwrap();
    wanda
        .becomes_as_changes::<Boss>()
        .unwrap()
        .set(Boss::level, 7)
        .update(db)
        .await
        .unwrap();
    json!(stored(db)
        .await
        .into_iter()
        .filter(|r| r[0] == 2)
        .collect::<Vec<_>>())
}

/// I06 `inheritance_column = nil`: `type` is an ordinary column, whatever it holds.
async fn i06(db: &Db) -> Value {
    Note::new()
        .set(Note::r#type, "Other::Thing")
        .set(Note::body, "made")
        .create(db)
        .await
        .unwrap();
    let rows = Note::query().order(Note::id.asc()).all(db).await.unwrap();
    json!(rows
        .iter()
        .map(|n| json!([n.id.into_inner(), n.r#type, n.body]))
        .collect::<Vec<_>>())
}
