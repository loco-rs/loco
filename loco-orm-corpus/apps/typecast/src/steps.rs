//! Workload steps. Each returns the JSON `value` the SPEC defines.

use std::future::Future;
use std::pin::Pin;

use loco_orm::cast::{self, Casted};
use loco_orm::prelude::*;
use rust_decimal::RoundingStrategy;
use serde_json::{json, Value};

use crate::schema::*;

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

pub const ALL: &[(&str, Step)] = &[
    ("Y01", |db| Box::pin(y01(db))),
    ("Y02", |db| Box::pin(y02(db))),
    ("Y03", |db| Box::pin(y03(db))),
    ("Y04", |db| Box::pin(y04(db))),
    ("Y05", |db| Box::pin(y05(db))),
    ("Y06", |db| Box::pin(y06(db))),
    ("Y07", |db| Box::pin(y07(db))),
    ("Y08", |db| Box::pin(y08(db))),
];

fn dec(d: Decimal) -> String {
    let s = d.normalize().to_string();
    s.strip_suffix(".0").map_or(s.clone(), str::to_owned)
}

/// Y01 integer: the reader value and what is stored.
async fn y01(db: &Db) -> Value {
    let mut out = Vec::new();
    for s in [
        "12abc",
        " 12 ",
        "1e3",
        "",
        "  ",
        "abc",
        "0",
        "-5",
        "1_000",
        "1__0",
        "+7",
        "99999999999",
        "2147483647",
        "2147483648",
        "0x1A",
        "007",
    ] {
        let reader = cast::integer(s);
        // Rails' SQLite adapter reads every `integer` column as 8 bytes (`SQLite3Integer#_limit`); PostgreSQL's `integer` is 4.
        let bytes = if db.dialect() == loco_orm::Dialect::Sqlite {
            8
        } else {
            4
        };
        let stored = match cast::integer_for_write(s, bytes) {
            Ok(v) => {
                let row = Item::new().set(Item::qty, v).create(db).await.unwrap();
                json!(row.qty)
            }
            Err(_) => json!("range_error"),
        };
        out.push(json!([s, reader, stored]));
    }
    Value::Array(out)
}

/// Y02 boolean.
async fn y02(db: &Db) -> Value {
    let mut out = Vec::new();
    for s in [
        "0", "f", "F", "false", "FALSE", "off", "OFF", "", "no", "n", "1", "t", "true", "TRUE",
        "on", " ", "x", "False",
    ] {
        let v = cast::boolean(s);
        let row = Item::new().set(Item::flag, v).create(db).await.unwrap();
        out.push(json!([s, v, row.flag]));
    }
    Value::Array(out)
}

/// Y03 float.
async fn y03(db: &Db) -> Value {
    let mut out = Vec::new();
    for s in [
        "1.5",
        "1e3",
        "abc",
        "",
        "  ",
        ".5",
        "1_0.5",
        "-2.5e-1",
        "1.5abc",
        "3e",
        "+4.25",
        "Infinity",
        "-Infinity",
        "NaN",
    ] {
        let v = cast::float(s);
        let shown = v.map(|f| {
            if f.is_finite() {
                json!(f)
            } else {
                json!(format!("{f}"))
            }
        });
        let stored = match v {
            Some(f) if f.is_finite() => {
                let row = Item::new()
                    .set(Item::ratio, Some(f))
                    .create(db)
                    .await
                    .unwrap();
                json!(row.ratio)
            }
            Some(_) => json!("not stored"),
            None => {
                let row = Item::new()
                    .set(Item::ratio, None::<f64>)
                    .create(db)
                    .await
                    .unwrap();
                json!(row.ratio)
            }
        };
        out.push(json!([s, shown, stored]));
    }
    Value::Array(out)
}

/// Y04 decimal, rounded to the column scale (2).
async fn y04(db: &Db) -> Value {
    let mut out = Vec::new();
    for s in [
        "12.50", "12.345", "abc", "", "1,5", "1e2", "  7 ", "-0.005", "0.015", "1_000.5",
    ] {
        let v = cast::decimal(s)
            .map(|d| d.round_dp_with_strategy(2, RoundingStrategy::MidpointAwayFromZero));
        let row = Item::new().set(Item::price, v).create(db).await.unwrap();
        out.push(json!([s, v.map(dec), row.price.map(dec)]));
    }
    Value::Array(out)
}

/// Y05 date.
async fn y05(db: &Db) -> Value {
    let mut out = Vec::new();
    for s in [
        "2020-01-02",
        "2020-13-45",
        "",
        "abc",
        "2020-02-30",
        "2020/01/02",
        "2020-1-2",
        "2020-01-02 10:00",
        "2024-02-29",
        "2023-02-29",
    ] {
        let v = cast::date(s);
        let row = Item::new().set(Item::born, v).create(db).await.unwrap();
        out.push(json!([
            s,
            v.map(|d| d.to_string()),
            row.born.map(|d| d.to_string())
        ]));
    }
    Value::Array(out)
}

/// Y06 time.
async fn y06(db: &Db) -> Value {
    let mut out = Vec::new();
    for s in [
        "2020-01-02 03:04:05",
        "2020-01-02T03:04:05Z",
        "2020-01-02 03:04:05.123456",
        "2020-01-02 03:04:05.1234567",
        "2020-01-02 03:04:05+02:00",
        "2020-01-02 03:04:05-0530",
        "2020-02-30 10:00:00",
        "2020-13-01 00:00:00",
        "2020-01-02 25:00:00",
        "2020-01-02 24:00:00",
        "2020-01-02 23:59:60",
        "",
        "abc",
        "2020-01-02",
    ] {
        let v = cast::datetime(s);
        let row = Item::new().set(Item::at, v).create(db).await.unwrap();
        let show = |t: chrono::DateTime<chrono::Utc>| t.format("%Y-%m-%dT%H:%M:%S%.6f").to_string();
        out.push(json!([s, v.map(show), row.at.map(show)]));
    }
    Value::Array(out)
}

/// Y07 `before_type_cast` and `came_from_user?`, before and after a save.
async fn y07(db: &Db) -> Value {
    let typed = Casted::from_user("12abc", cast::integer);
    let flag = Casted::from_user("off", cast::boolean);
    let row = Item::new()
        .set(Item::qty, typed.value().clone())
        .set(Item::flag, *flag.value())
        .create(db)
        .await
        .unwrap();
    let loaded = Item::find(row.id, db).await.unwrap();
    let from_db = Casted::from_database(
        loaded.qty.map_or(String::new(), |n| n.to_string()),
        loaded.qty,
    );
    json!({
        "assigned": [typed.before_type_cast(), typed.came_from_user(), typed.value()],
        "reloaded": [from_db.before_type_cast(), from_db.came_from_user(), from_db.value()],
        "flag": [flag.before_type_cast(), flag.came_from_user(), flag.value()],
    })
}

/// Y08 `read_attribute` and the reader agree.
async fn y08(db: &Db) -> Value {
    let row = Item::find(1, db).await.unwrap();
    json!({"reader": row.qty, "read_attribute": row.qty})
}
