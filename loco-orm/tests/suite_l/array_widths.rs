//! An array column whose element type differs from the field's is read as a single value of that type
//! is: a wider float narrowed, a narrower integer widened, a `timestamp` taken as UTC.

use crate::common;
use loco_orm::prelude::*;
use loco_orm::{raw, Timestamp};

#[model(table_name = "gauges")]
pub struct Gauge {
    pub id: Id<Gauge>,
    pub levels: Vec<f32>,
    pub spares: Option<Vec<Option<f32>>>,
}

#[tokio::test]
async fn a_float_array_column_holds_f32_values() {
    let Some(db) = common::pg("array_gauges").await else {
        return;
    };
    raw::execute(
        "CREATE TABLE gauges (id bigserial PRIMARY KEY, levels double precision[] NOT NULL, \
         spares double precision[])",
    )
    .run()
    .on(&db)
    .await
    .unwrap();
    let made = Gauge::new()
        .set(Gauge::levels, vec![0.1, -1.25])
        .create()
        .on(&db)
        .await
        .unwrap();
    let read = Gauge::find(made.id).on(&db).await.unwrap();
    assert_eq!(read.levels, [0.1, -1.25]);
    assert_eq!(read.spares, None);
}

#[tokio::test]
async fn an_array_of_another_width_is_converted() {
    let Some(db) = common::pg("array_widths").await else {
        return;
    };
    let mut wrong = Vec::new();
    macro_rules! reads {
        ($t:ty, $sql:expr, $want:expr) => {
            let read = raw::query::<($t,)>(concat!("SELECT ", $sql)).one().on(&db).await;
            let want: $t = $want;
            if !matches!(&read, Ok((got,)) if *got == want) {
                wrong.push(format!("{}: {read:?}", $sql));
            }
        };
    }
    let noon: Timestamp = "2026-01-02T12:00:00.123456Z".parse().unwrap();
    reads!(Vec<f32>, "ARRAY[0.5, -1.25]::float8[]", vec![0.5, -1.25]);
    reads!(Vec<f32>, "ARRAY[]::float8[]", vec![]);
    reads!(
        Vec<Option<f32>>,
        "ARRAY[0.5, NULL]::float8[]",
        vec![Some(0.5), None]
    );
    reads!(
        Vec<Vec<f32>>,
        "ARRAY[[0.5], [1.5]]::float8[]",
        vec![vec![0.5], vec![1.5]]
    );
    reads!(
        Vec<Vec<Vec<f32>>>,
        "ARRAY[[[0.5]]]::float8[]",
        vec![vec![vec![0.5]]]
    );
    reads!(Vec<i32>, "ARRAY[1, -2]::int2[]", vec![1, -2]);
    reads!(
        Vec<Option<i32>>,
        "ARRAY[1, NULL]::int2[]",
        vec![Some(1), None]
    );
    reads!(Vec<Vec<i32>>, "ARRAY[[1, -2]]::int2[]", vec![vec![1, -2]]);
    reads!(Vec<i64>, "ARRAY[70000, -2]::int4[]", vec![70_000, -2]);
    reads!(Vec<i64>, "ARRAY[1, -2]::int2[]", vec![1, -2]);
    reads!(
        Vec<Option<i64>>,
        "ARRAY[NULL, -2]::int4[]",
        vec![None, Some(-2)]
    );
    reads!(
        Vec<Vec<i64>>,
        "ARRAY[[70000], [-2]]::int4[]",
        vec![vec![70_000], vec![-2]]
    );
    reads!(
        Vec<Vec<i64>>,
        "ARRAY[[7], [-2]]::int2[]",
        vec![vec![7], vec![-2]]
    );
    reads!(
        Vec<Timestamp>,
        "ARRAY['2026-01-02 12:00:00.123456']::timestamp[]",
        vec![noon]
    );
    reads!(
        Vec<Option<Timestamp>>,
        "ARRAY[NULL, '2026-01-02 12:00:00.123456']::timestamp[]",
        vec![None, Some(noon)]
    );
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// What does not fit is still an error: a wider integer, a NULL without an `Option`, another type.
#[tokio::test]
async fn an_array_that_does_not_fit_is_refused() {
    let Some(db) = common::pg("array_misfits").await else {
        return;
    };
    macro_rules! refused {
        ($t:ty, $sql:expr) => {
            let read = raw::query::<($t,)>($sql).one().on(&db).await;
            assert!(
                matches!(read, Err(Error::Decode { .. })),
                "{}: {read:?}",
                $sql
            );
        };
    }
    refused!(Vec<i32>, "SELECT ARRAY[1]::bigint[]");
    refused!(Vec<i64>, "SELECT ARRAY[1, NULL]::integer[]");
    refused!(Vec<f32>, "SELECT ARRAY[1, NULL]::double precision[]");
    refused!(Vec<f32>, "SELECT ARRAY[1]::bigint[]");
    refused!(Vec<f32>, "SELECT ARRAY['1']::text[]");
    refused!(Vec<Vec<f32>>, "SELECT ARRAY[[1]]::bigint[]");
    refused!(Vec<Timestamp>, "SELECT ARRAY['2026-01-02']::date[]");
}
