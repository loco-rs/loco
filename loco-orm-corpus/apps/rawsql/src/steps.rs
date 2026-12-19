//! Workload steps. Each returns the JSON `value` the SPEC defines.

use std::future::Future;
use std::pin::Pin;

use loco_orm::prelude::*;
use loco_orm::raw::quoting::quote;
use loco_orm::raw::Cast;
use loco_orm::types::Bind;
use serde_json::{json, Value};

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

pub const ALL: &[(&str, Step)] = &[
    ("R01", |db| Box::pin(r01(db))),
    ("R02", |db| Box::pin(r02(db))),
    ("R03", |db| Box::pin(r03(db))),
    ("R04", |db| Box::pin(r04(db))),
    ("R05", |db| Box::pin(r05(db))),
    ("R06", |db| Box::pin(r06(db))),
    ("R07", |db| Box::pin(r07(db))),
];

fn cell(c: &Cast) -> Value {
    match c {
        Cast::Null => Value::Null,
        Cast::Int(i) => json!(i),
        Cast::Float(f) => json!(f),
        Cast::Text(t) => json!(t),
    }
}

/// R01 `find_by_sql(["... WHERE qty > ? AND name LIKE ?", 4, "b%"])`.
async fn r01(db: &Db) -> Value {
    let rows: Vec<(i64, String)> =
        raw::query("SELECT id, name FROM items WHERE qty > ? AND name LIKE ? ORDER BY id")
            .bind(4)
            .bind("b%".to_owned())
            .portable()
            .all(db)
            .await
            .unwrap();
    json!(rows
        .into_iter()
        .map(|(i, n)| json!([i, n]))
        .collect::<Vec<_>>())
}

/// R02 `select_all`.
async fn r02(db: &Db) -> Value {
    let rs = raw::select_all("SELECT id, name, note, price FROM items ORDER BY id")
        .run(db)
        .await
        .unwrap();
    let rows: Vec<Vec<Value>> = rs
        .rows()
        .iter()
        .map(|r| r.iter().map(cell).collect())
        .collect();
    json!({"columns": rs.columns(), "rows": rows})
}

/// R03 `select_value`, `select_values`, `select_rows`.
async fn r03(db: &Db) -> Value {
    let count = raw::select_all("SELECT COUNT(*) FROM items")
        .run(db)
        .await
        .unwrap();
    let names = raw::select_all("SELECT name FROM items ORDER BY id")
        .run(db)
        .await
        .unwrap();
    let rows = raw::select_all("SELECT id, qty FROM items WHERE qty > 0 ORDER BY id")
        .run(db)
        .await
        .unwrap();
    json!({
        "value": count.rows().first().and_then(|r| r.first()).map(cell),
        "values": names.rows().iter().map(|r| cell(&r[0])).collect::<Vec<_>>(),
        "rows": rows.rows().iter().map(|r| r.iter().map(cell).collect::<Vec<_>>()).collect::<Vec<_>>(),
    })
}

/// R04 an empty `exec_query` keeps its columns.
async fn r04(db: &Db) -> Value {
    let rs = raw::exec_query("SELECT id, name FROM items WHERE 1 = 0")
        .run(db)
        .await
        .unwrap();
    json!({"columns": rs.columns(), "rows": rs.rows().len()})
}

/// R05 `sanitize_sql_array`, `sanitize_sql_like`.
async fn r05(db: &Db) -> Value {
    let d = db.dialect();
    let array = raw::condition("name = ? AND qty > ? AND note IS ?")
        .bind("o'x".to_owned())
        .bind(3)
        .bind_null()
        .sanitized(d)
        .unwrap();
    let like = loco_orm::expr::sanitize_like("50%_off\\x", '\\');
    let named = raw::condition("qty BETWEEN :lo AND :hi")
        .bind_named("lo", 1)
        .bind_named("hi", 9)
        .sanitized(d)
        .unwrap();
    json!({"array": array, "like": like, "named": named})
}

/// R06 `connection.quote`.
async fn r06(db: &Db) -> Value {
    let d = db.dialect();
    let q = |b: Bind| quote(&b, d).unwrap();
    json!({
        "string": q(Bind::Text("it's".into())),
        "int": q(Bind::I64(42)),
        "negative": q(Bind::I64(-7)),
        "float": q(Bind::F64(2.5)),
        "nan": q(Bind::F64(f64::NAN)),
        "inf": q(Bind::F64(f64::INFINITY)),
        "true": q(Bind::Bool(true)),
        "false": q(Bind::Bool(false)),
    })
}

/// R07 `exec_update`, `exec_delete`, `insert`.
async fn r07(db: &Db) -> Value {
    let updated = raw::execute("UPDATE items SET qty = qty + 1 WHERE qty > 5")
        .run(db)
        .await
        .unwrap();
    let deleted = raw::execute("DELETE FROM items WHERE qty = 0")
        .run(db)
        .await
        .unwrap();
    // Rails `connection.insert(sql, nil, "id")` is `INSERT .. RETURNING "id"` on SQLite and PostgreSQL alike.
    let id = raw::insert("INSERT INTO items (name, qty) VALUES ('omega', 9)").returning("id");
    let id = id.run(db).await.unwrap();
    let read =
        raw::insert("INSERT INTO items (name, qty) VALUES ('sigma', 3)").read_back("items", "id");
    let read = read.run(db).await.unwrap();
    json!({"updated": updated, "deleted": deleted, "insert_id": id, "read_back_id": read})
}
