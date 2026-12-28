//! An array holding a value that PostgreSQL would change is refused by every write, wherever it stands. An array is sent
//! as text, so nothing after the renderer can see what is in it.
use super::common::pg;
use super::*;
use loco_orm::{Error, Time};

#[model(table_name = "array_values")]
pub struct Shift {
    pub id: Id<Shift>,
    pub starts: Vec<Time>,
    pub name: String,
    pub ends: Vec<Time>,
}

fn at(time: &str) -> Vec<Time> {
    vec!["08:00:00".parse().unwrap(), time.parse().unwrap()]
}

/// A row with a leap second, which PostgreSQL would store as the next one, in the column `bad`.
fn shift(name: String, bad: Option<&str>) -> loco_orm::write::Build<Shift> {
    let of = |column| {
        at(if bad == Some(column) {
            "23:59:60"
        } else {
            "17:00:00"
        })
    };
    Shift::new()
        .set(Shift::starts, of("starts"))
        .set(Shift::name, name)
        .set(Shift::ends, of("ends"))
}

fn is_refused<T: std::fmt::Debug>(out: Result<T>, column: &str, what: &str) {
    assert!(
        matches!(&out, Err(Error::UnstorableValue { column: Some(c), .. }) if c == column),
        "{what}, {column}: {out:?}"
    );
}

#[tokio::test]
async fn every_write_refuses_an_array_with_a_value_that_would_change() {
    let Some(db) = pg("own_array_values").await else {
        return;
    };
    let db = &db;
    run(
        db,
        "CREATE TABLE array_values (id bigserial PRIMARY KEY, starts time[] NOT NULL, name text NOT NULL UNIQUE, \
         ends time[] NOT NULL)",
    )
    .await;
    // A second insert of as many rows has its text from the first one.
    for size in [3, 200] {
        let good = (0..size).map(|n| shift(format!("good {size} {n}"), None));
        Shift::insert_all(good).run().on(db).await.unwrap();
    }
    let kept = shift("kept".to_owned(), None)
        .create()
        .on(db)
        .await
        .unwrap();
    let before = Shift::count().on(db).await.unwrap();

    for column in ["starts", "ends"] {
        let one = shift("one".to_owned(), Some(column)).create().on(db).await;
        is_refused(one, column, "create");
        for size in [1, 3, 200] {
            for bad in [0, size - 1] {
                let rows = || {
                    (0..size).map(move |n| shift(format!("new {n}"), (n == bad).then_some(column)))
                };
                let what = format!("row {bad} of {size}");
                let out = Shift::insert_all(rows()).run().on(db).await;
                is_refused(out, column, &format!("insert_all, {what}"));
                let out = Shift::upsert_all(rows())
                    .on_conflict(Shift::name)
                    .update_all_columns()
                    .run()
                    .on(db)
                    .await;
                is_refused(out, column, &format!("upsert_all, {what}"));
            }
        }
        let leap = at("23:59:60");
        let change = kept.clone().change();
        let change = if column == "starts" {
            change.set(Shift::starts, leap.clone())
        } else {
            change
                .set(Shift::name, "changed")
                .set(Shift::ends, leap.clone())
        };
        is_refused(change.update().on(db).await, column, "update");
        let all = Shift::filter(Shift::name.eq("kept")).change();
        let all = if column == "starts" {
            all.set(Shift::starts, leap)
        } else {
            all.set(Shift::name, "same").set(Shift::ends, leap)
        };
        let out = all.update_all().on(db).await;
        is_refused(out, column, "update_all");
    }
    assert_eq!(Shift::count().on(db).await.unwrap(), before);
    assert_eq!(Shift::find(kept.id).on(db).await.unwrap(), kept);
}
