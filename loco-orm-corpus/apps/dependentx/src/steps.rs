//! Workload steps. Each returns the JSON `value` the SPEC defines.

use std::future::Future;
use std::pin::Pin;

use loco_orm::prelude::*;
use serde_json::{json, Value};

use crate::schema::*;

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

pub const ALL: &[(&str, Step)] = &[
    ("D01", |db| Box::pin(d01(db))),
    ("D02", |db| Box::pin(d02(db))),
    ("D03", |db| Box::pin(d03(db))),
    ("D04", |db| Box::pin(d04(db))),
    ("D05", |db| Box::pin(d05(db))),
    ("D06", |db| Box::pin(d06(db))),
];

async fn count(table: &str, db: &Db) -> i64 {
    let (n,): (i64,) = raw::query(&format!("SELECT COUNT(*) FROM {table}"))
        .one(db)
        .await
        .unwrap();
    n
}

async fn left(db: &Db) -> Value {
    let mut out = serde_json::Map::new();
    for table in [
        "companies",
        "employees",
        "logos",
        "notes",
        "memos",
        "locks",
        "guards",
        "projects",
        "tasks",
        "subtasks",
        "skills",
        "assignments",
        "badges",
    ] {
        out.insert(table.to_owned(), json!(count(table, db).await));
    }
    Value::Object(out)
}

/// D01 destroy a company with every kind of dependent.
async fn d01(db: &Db) -> Value {
    take_history();
    Company::find(1, db)
        .await
        .unwrap()
        .destroy(db)
        .await
        .unwrap();
    let log = take_history();
    let nullified: Vec<(i64,)> = raw::query("SELECT COUNT(*) FROM memos WHERE company_id IS NULL")
        .all(db)
        .await
        .unwrap();
    json!({"log": log, "left": left(db).await, "memos_nullified": nullified[0].0})
}

/// D02 `restrict_with_exception`.
async fn d02(db: &Db) -> Value {
    take_history();
    let result = Company::find(2, db).await.unwrap().destroy(db).await;
    let message = match result {
        Ok(_) => "deleted".to_owned(),
        Err(Error::ForeignKeyViolation(v)) => v.message,
        Err(e) => e.to_string(),
    };
    json!({"error": message, "log": take_history(), "left": left(db).await})
}

/// D03 `restrict_with_error`.
async fn d03(db: &Db) -> Value {
    take_history();
    let result = Company::find(3, db).await.unwrap().destroy(db).await;
    let message = match result {
        Ok(_) => json!("deleted"),
        Err(Error::Validation(errors)) => json!(errors.full_messages().first().cloned()),
        Err(e) => json!(e.to_string()),
    };
    json!({"result": message, "log": take_history(), "left": left(db).await})
}

/// D04 destroying through a `has_many through` removes the join row only.
async fn d04(db: &Db) -> Value {
    take_history();
    let e3 = Employee::find(3, db).await.unwrap();
    let rust = Skill::find(1, db).await.unwrap();
    e3.assoc(Employee::skills).destroy(&rust, db).await.unwrap();
    let assignments = count("assignments", db).await;
    let skills = count("skills", db).await;
    json!({"assignments": assignments, "skills": skills, "log": take_history()})
}

/// D05 `belongs_to :holder, dependent: :destroy`.
async fn d05(db: &Db) -> Value {
    take_history();
    Badge::find(1, db).await.unwrap().destroy(db).await.unwrap();
    json!({"log": take_history(), "companies": count("companies", db).await, "badges": count("badges", db).await})
}

/// D06 destroying a record directly, then a tree through its owner.
async fn d06(db: &Db) -> Value {
    take_history();
    Employee::find(3, db)
        .await
        .unwrap()
        .destroy(db)
        .await
        .unwrap();
    let direct = take_history();
    Company::find(5, db)
        .await
        .unwrap()
        .destroy(db)
        .await
        .unwrap();
    json!({"direct": direct, "by_company": take_history(), "left": left(db).await})
}
