//! `t.array(.., |e| e.float())` is the column of a `Vec<f32>` field.

#![allow(clippy::panic, clippy::unwrap_used, non_upper_case_globals)]

use super::common;

use common::F;
use loco_orm::migrate::prelude::*;
use loco_orm::migrate::{DumpOptions, Migrator};
use loco_orm::prelude::*;
use loco_orm::raw;

#[model(table_name = "samples")]
pub struct Sample {
    pub id: Id<Self>,
    pub small: Vec<f32>,
    pub maybe: Option<Vec<f32>>,
    pub large: Vec<f64>,
}

fn samples(s: &mut Schema) {
    s.create_table("samples", |t| {
        t.id();
        t.array("small", |e| {
            e.float();
        });
        t.array("maybe", |e| {
            e.float();
        })
        .null();
        t.array("large", |e| {
            e.double();
        });
    });
}

#[tokio::test]
async fn an_f32_vector_round_trips() {
    let Some(db) = common::pg("float_arrays").await else {
        return;
    };
    Migrator::new(&db, Migrations::new().add(1, "samples", F(samples)))
        .up()
        .await
        .unwrap();
    let types = "SELECT format_type(atttypid, atttypmod) FROM pg_attribute \
                 WHERE attrelid = 'samples'::regclass AND attname IN ('small', 'maybe', 'large') \
                 ORDER BY attnum";
    let made: Vec<(String,)> = raw::query(types).all().on(&db).await.unwrap();
    let names: Vec<&str> = made.iter().map(|(t,)| t.as_str()).collect();
    assert_eq!(names, ["real[]", "real[]", "double precision[]"]);

    let row = Sample::create(NewSample {
        small: vec![0.1, -2.5],
        maybe: Some(vec![f32::MAX]),
        large: vec![0.1],
    })
    .on(&db)
    .await
    .unwrap();
    assert_eq!(row.small, [0.1, -2.5]);
    let found = Sample::filter(Sample::small.eq(vec![0.1_f32, -2.5]))
        .first()
        .on(&db)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(found.id, row.id);
    assert_eq!(found.maybe, Some(vec![f32::MAX]));
    assert_eq!(found.large, [0.1]);

    // The dump makes the same columns.
    let dump = db
        .dump_schema(&DumpOptions::default())
        .await
        .unwrap()
        .render();
    assert_eq!(dump.matches("e.float()").count(), 2, "{dump}");
    assert_eq!(dump.matches("e.double()").count(), 1, "{dump}");
}
