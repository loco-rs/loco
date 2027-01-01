//! A JSON document that is one number keeps every digit. SQLite gives a `json` column numeric
//! affinity, so it stores such a document as a number, not as text.

use super::common::{pg, sqlite};
use crate::scratch;
use loco_orm::migrate::{Change, Migrations, Migrator, Schema};
use loco_orm::prelude::*;
use loco_orm::{Json, LenientJson};
use serde_json::{json, Value};

#[model(table_name = "json_scalars")]
pub struct JsonScalar {
    pub id: Id<Self>,
    pub doc: Option<Value>,
    pub double: Option<Json<f64>>,
    pub lenient: Option<LenientJson<f64>>,
}

struct CreateJsonScalars;

impl Change for CreateJsonScalars {
    fn change(&self, s: &mut Schema) {
        s.create_table("json_scalars", |t| {
            t.id();
            t.json("doc").null();
            t.json("double").null();
            t.json("lenient").null();
        });
    }
}

#[tokio::test]
async fn a_bare_number_keeps_every_digit() {
    // A file database in WAL mode reads on connections of its own.
    let path = scratch::path(format!("loco-orm-json-{}.db", std::process::id()));
    let file = Db::connect(&format!("sqlite://{}?mode=rwc", path.display()))
        .await
        .unwrap();
    let mut all = vec![sqlite().await, file];
    all.extend(pg("json_scalars").await);
    for db in &all {
        Migrator::new(
            db,
            Migrations::new().add(20_240_101_000_001, "create", CreateJsonScalars),
        )
        .up()
        .await
        .unwrap();
        for v in [
            std::f64::consts::PI,
            -std::f64::consts::E,
            0.1 + 0.2,
            f64::MAX,
            f64::MIN,
            f64::MIN_POSITIVE,
            f64::EPSILON,
            5e-324,
            1e20,
            1e300,
            123_456_789_012_345.67,
        ] {
            let made = JsonScalar::new()
                .set(JsonScalar::doc, json!(v))
                .set(JsonScalar::double, Json(v))
                .set(JsonScalar::lenient, LenientJson::new(v))
                .create()
                .on(db)
                .await
                .unwrap();
            let read = JsonScalar::find(made.id).on(db).await.unwrap();
            for row in [made, read] {
                let doc = row.doc.as_ref().and_then(Value::as_f64);
                assert_eq!(doc, Some(v), "{v:e}");
                assert_eq!(row.double, Some(Json(v)), "{v:e}");
                assert_eq!(row.lenient.and_then(|l| l.value), Some(v), "{v:e}");
            }
            let found = JsonScalar::filter(JsonScalar::doc.eq(json!(v)))
                .count()
                .on(db)
                .await
                .unwrap();
            assert_eq!(found, 1, "{v:e}");
        }
        assert_eq!(JsonScalar::all().on(db).await.unwrap().len(), 11);
        // Integers, and numbers inside a string or an array.
        for doc in [
            json!(i64::MAX),
            json!(i64::MIN),
            json!("3.14159265358979312"),
            json!([f64::MAX, 0.1 + 0.2]),
        ] {
            let made = JsonScalar::new()
                .set(JsonScalar::doc, doc.clone())
                .create()
                .on(db)
                .await
                .unwrap();
            let read = JsonScalar::find(made.id).on(db).await.unwrap();
            assert_eq!(read.doc, Some(doc));
        }
    }
}

/// The text Rails 8.1 leaves in the column for the same documents.
#[tokio::test]
async fn a_float_is_stored_with_the_digits_rails_stores() {
    let floats = json!([1e15, 1e16, 1e20, 1e23, 1.1e25, -1.5e22, 1e-4, 1e-5, 1.5e-7, 0.0, 2.0]);
    let sqlite_text = "[1000000000000000.0,1.0e+16,1.0e+20,1.0e+23,1.1e+25,-1.5e+22,0.0001,\
                       1.0e-05,1.5e-07,0.0,2.0]";
    let pg_text = "[1000000000000000.0, 10000000000000000, 100000000000000000000, \
                   100000000000000000000000, 11000000000000000000000000, \
                   -15000000000000000000000, 0.0001, 0.000010, 0.00000015, 0.0, 2.0]";
    let mut all = vec![(sqlite().await, "doc", sqlite_text)];
    if let Some(db) = pg("json_float_digits").await {
        all.push((db, "doc::text", pg_text));
    }
    for (db, column, text) in &all {
        Migrator::new(
            db,
            Migrations::new().add(20_240_101_000_001, "create", CreateJsonScalars),
        )
        .up()
        .await
        .unwrap();
        // One row goes by INSERT, many by COPY where the server has it.
        JsonScalar::new()
            .set(JsonScalar::doc, floats.clone())
            .create()
            .on(db)
            .await
            .unwrap();
        let many = (0..300).map(|_| JsonScalar::new().set(JsonScalar::doc, floats.clone()));
        JsonScalar::insert_all(many).run().on(db).await.unwrap();
        let other = JsonScalar::filter(raw::condition(&format!("{column} <> '{text}'")))
            .count()
            .on(db)
            .await
            .unwrap();
        assert_eq!((other, JsonScalar::count().on(db).await.unwrap()), (0, 301));
        let found = JsonScalar::filter(JsonScalar::doc.eq(floats.clone())).count();
        assert_eq!(found.on(db).await.unwrap(), 301);
    }
}
