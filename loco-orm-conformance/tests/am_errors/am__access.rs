//! `activemodel/test/cases/access_test.rb`: 4 manifest rows.
//!
//! `slice` answers name and value pairs in the order asked for; a tuple of columns is Ruby's list and its
//! array at once.

use crate::support::bind;
use loco_orm_conformance::prelude::*;
use serde_json::{Map, Value};

#[model(primary_key = none)]
struct Point {
    x: i64,
    y: i64,
    z: i64,
}

fn point() -> Point {
    Point {
        x: 123,
        y: 456,
        z: 789,
    }
}

fn list<T: Into<i64>>((a, b): (T, T)) -> Vec<i64> {
    vec![a.into(), b.into()]
}

#[tokio::test]
async fn am__access__test_slice() {
    let _cx = Cx::active_model().await;
    let slice = point().slice((Point::z, Point::x));
    let names: Vec<&str> = slice.iter().map(|(name, _)| *name).collect();
    check("L35", &names);
    // Each pair is read under a string and under a symbol key: one name here.
    for (at, (_, value)) in slice.iter().enumerate() {
        check(&format!("L38#{at}"), &bind(value));
        check(&format!("L39#{at}"), &bind(value));
    }
}

#[tokio::test]
async fn am__access__test_slice_with_array() {
    let _cx = Cx::active_model().await;
    let columns = (Point::z, Point::x);
    let slice: Map<String, Value> = point()
        .slice(columns)
        .iter()
        .map(|(name, value)| ((*name).to_owned(), bind(value)))
        .collect();
    check("L45", &Value::Object(slice));
}

#[tokio::test]
async fn am__access__test_values_at() {
    let _cx = Cx::active_model().await;
    check("L49", &list(point().values_at((Point::x, Point::z))));
    check("L50", &list(point().values_at((Point::z, Point::x))));
}

#[tokio::test]
async fn am__access__test_values_at_with_array() {
    let _cx = Cx::active_model().await;
    let columns = (Point::x, Point::z);
    check("L54", &list(point().values_at(columns)));
    let columns = (Point::z, Point::x);
    check("L55", &list(point().values_at(columns)));
}
