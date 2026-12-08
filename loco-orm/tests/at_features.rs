//! Unit AT (D254): attribute predicates (`present`, `predicate`). Behaviour runs on
//! SQLite always and on PostgreSQL when `ORM_PG_URL` is set. `docs/guide/querying.md` §141.

#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines
)]

#[path = "w4_support/common.rs"]
mod common;

use chrono::NaiveDate;
use loco_orm::prelude::*;
use loco_orm::sql;
use loco_orm::{raw, Attribute, Dialect};

/// `Item`: one column of each kind a predicate answers differently.
#[model(table = "at_items")]
pub struct Item {
    pub id: Id<Item>,
    pub title: Option<String>,
    pub qty: Option<i32>,
    pub ratio: Option<f64>,
    pub active: Option<bool>,
    pub born: Option<Date>,
    pub at: Option<NaiveDateTime>,
    pub doc: Option<serde_json::Value>,
}

fn ddl(dialect: Dialect) -> Vec<&'static str> {
    match dialect {
        Dialect::Sqlite => vec![
            "CREATE TABLE at_items (id INTEGER PRIMARY KEY AUTOINCREMENT, title TEXT, qty INTEGER, ratio REAL, active BOOLEAN, born DATE, at DATETIME, doc JSON)",
        ],
        Dialect::Postgres => vec![
            "CREATE TABLE at_items (id bigserial PRIMARY KEY, title text, qty integer, ratio double precision, active boolean, born date, at timestamp, doc jsonb)",
        ],
        _ => vec![],
    }
}

async fn databases(name: &str) -> Vec<Db> {
    let mut out = Vec::new();
    for db in common::dbs(name).await {
        for statement in ddl(db.dialect()) {
            raw::execute(statement).run(&db).await.unwrap();
        }
        out.push(db);
    }
    out
}

// ---- attribute predicates -------------------------------------------------------------

#[tokio::test]
async fn guide_present_on_a_create_shape() {
    let shape = Item::new()
        .title("hello there!".to_owned())
        .at(NaiveDate::from_ymd_opt(2020, 1, 2)
            .unwrap()
            .and_hms_opt(3, 4, 5)
            .unwrap())
        .qty(0);
    assert!(shape.present(Item::title));
    assert!(shape.present(Item::at));
    assert!(shape.present(Item::qty), "0 is present");
    assert!(!shape.present(Item::doc));
    let blank = Item::new().title(String::new());
    assert!(
        !blank.present(Item::title),
        "an empty string is not present"
    );
    let spaces = Item::new().title("  ".to_owned());
    assert!(
        spaces.present(Item::title),
        "attribute_present? does not strip"
    );
    assert!(!spaces.predicate(Item::title), "title? does");
}

#[tokio::test]
async fn guide_present_with_booleans_and_after_a_round_trip() {
    for db in databases("at_bool").await {
        assert!(Item::new().active(false).present(Item::active));
        assert!(Item::new().active(true).present(Item::active));
        assert!(!Item::new().present(Item::active));
        let stored = Item::new().active(false).create(&db).await.unwrap();
        let found = Item::find(stored.id, &db).await.unwrap();
        assert!(found.present(Item::active));
        assert!(
            !found.predicate(Item::active),
            "false is present but not true"
        );
        assert!(!found.present(Item::title));
    }
}

#[tokio::test]
async fn guide_predicates_by_type() {
    for db in databases("at_types").await {
        let strings = [
            (None, false),
            (Some(""), false),
            (Some(" "), false),
            (Some("Name"), true),
            (Some("false"), true),
            (Some("0"), true),
        ];
        for (value, expected) in strings {
            let row = Item::new()
                .title(value.map(str::to_owned))
                .create(&db)
                .await
                .unwrap();
            let row = Item::find(row.id, &db).await.unwrap();
            assert_eq!(row.predicate(Item::title), expected, "{value:?}");
        }
        let numbers: [(Option<i32>, bool); 4] = [
            (None, false),
            (Some(0), false),
            (Some(1), true),
            (Some(-3), true),
        ];
        for (value, expected) in numbers {
            let shape = match value {
                Some(n) => Item::new().qty(n),
                None => Item::new(),
            };
            let row = shape.create(&db).await.unwrap();
            let row = Item::find(row.id, &db).await.unwrap();
            assert_eq!(row.predicate(Item::qty), expected, "{value:?}");
        }
        let floats = Item::new().ratio(0.0).create(&db).await.unwrap();
        assert!(!Item::find(floats.id, &db)
            .await
            .unwrap()
            .predicate(Item::ratio));
        let moments = Item::new()
            .born(NaiveDate::from_ymd_opt(2020, 1, 2).unwrap())
            .at(NaiveDate::from_ymd_opt(2020, 1, 2)
                .unwrap()
                .and_hms_opt(3, 4, 5)
                .unwrap())
            .create(&db)
            .await
            .unwrap();
        let moments = Item::find(moments.id, &db).await.unwrap();
        assert!(moments.predicate(Item::born));
        assert!(moments.predicate(Item::at));
        let docs = [
            (serde_json::json!({"key": "value"}), true),
            (serde_json::json!({}), false),
            (serde_json::json!([]), false),
            (serde_json::json!([1]), true),
        ];
        for (value, expected) in docs {
            let row = Item::new().doc(value.clone()).create(&db).await.unwrap();
            let row = Item::find(row.id, &db).await.unwrap();
            assert_eq!(row.predicate(Item::doc), expected, "{value}");
            assert_eq!(row.present(Item::doc), expected, "{value}");
        }
    }
}

#[tokio::test]
async fn guide_predicate_of_a_computed_column() {
    for db in databases("at_computed").await {
        Item::new()
            .title("Budget".to_owned())
            .create(&db)
            .await
            .unwrap();
        let rows = Item::query()
            .select((
                Item::id,
                sql::val(1).eq(sql::val(2)),
                sql::val(2).eq(sql::val(2)),
            ))
            .all(&db)
            .await
            .unwrap();
        assert_eq!(rows.len(), 1);
        assert!(!rows[0].1.predicate());
        assert!(rows[0].2.predicate());
    }
}

#[test]
fn values_answer_without_a_model() {
    assert!(!String::new().present());
    assert!(" ".to_owned().present());
    assert!(!" ".to_owned().predicate());
    assert!(0_i32.present());
    assert!(!0_i32.predicate());
    assert!(!None::<bool>.present());
    assert!(Some(false).present());
    assert!(!Some(false).predicate());
}
