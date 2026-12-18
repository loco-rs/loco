//! Workload steps G01..G08 (D2103): NOT NULL defaults, expression and sequence defaults, what a
//! create returns, explicit nil, update to nil, reload, the schema's own description of a default.

use std::future::Future;
use std::pin::Pin;

use loco_orm::prelude::*;
use loco_orm::raw;
use serde_json::{json, Value};

use crate::schema::Thing;

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

macro_rules! steps {
    ($($id:literal => $f:ident),+ $(,)?) => {
        pub const ALL: &[(&str, Step)] = &[$(($id, |db| Box::pin($f(db)))),+];
    };
}

steps! {
    "G01" => g01, "G02" => g02, "G03" => g03, "G04" => g04,
    "G05" => g05, "G06" => g06, "G07" => g07, "G08" => g08,
}

fn view(t: &Thing) -> Value {
    json!({"label": t.label, "rank": t.rank, "seq": t.seq, "born": t.born.is_some(), "code": t.code,
           "flag": t.flag, "ratio": t.ratio, "price": t.price.map(|p| p.to_string())})
}

async fn external(db: &Db, sql: &str) {
    raw::execute(sql).run(db).await.unwrap();
}

fn outcome<T>(r: loco_orm::Result<T>) -> Value {
    match r {
        Ok(_) => json!("ok"),
        Err(e) => json!(e.label()),
    }
}

/// G01 `new`: the static defaults are there, the function and sequence defaults are not.
async fn g01(_db: &Db) -> Value {
    let n = Thing::new();
    json!({"label": n.attribute(Thing::label), "rank": n.attribute(Thing::rank), "flag": n.attribute(Thing::flag),
           "ratio": n.attribute(Thing::ratio), "price": n.attribute(Thing::price).map(|p| p.to_string()),
           "seq": n.attribute(Thing::seq), "born": n.attribute(Thing::born).is_some(),
           "code": n.attribute(Thing::code)})
}

/// G02 `create`: the function defaults come back (RETURNING).
async fn g02(db: &Db) -> Value {
    view(&Thing::new().create(db).await.unwrap())
}

/// G03 an explicit value beats the default; an explicit nil is NULL on a nullable column and
/// refused on a NOT NULL one.
async fn g03(db: &Db) -> Value {
    let given = Thing::new()
        .set(Thing::label, "given")
        .set(Thing::rank, 7)
        .set(Thing::code, Some("zz".to_owned()))
        .set(Thing::ratio, Some(2.5))
        .create(db)
        .await
        .unwrap();
    let nil_code = Thing::new()
        .set(Thing::code, None)
        .set(Thing::ratio, None)
        .create(db)
        .await
        .unwrap();
    json!({"given": view(&given), "nil": view(&nil_code)})
}

/// G04 an update to nil is NULL, not the default; a reload sees the stored row.
async fn g04(db: &Db) -> Value {
    let t = Thing::new().create(db).await.unwrap();
    let t = t
        .change()
        .set(Thing::ratio, None)
        .set(Thing::code, None)
        .update(db)
        .await
        .unwrap();
    let after = view(&t);
    let reloaded = view(&t.reload(db).await.unwrap());
    json!({"after": after, "reloaded": reloaded})
}

/// G05 a reload picks up a change made outside.
async fn g05(db: &Db) -> Value {
    let t = Thing::new().create(db).await.unwrap();
    external(
        db,
        &format!(
            "update things set label = 'outside', rank = 9, price = 1.25 where id = {}",
            t.id.get()
        ),
    )
    .await;
    json!({"held": view(&t), "reloaded": view(&t.reload(db).await.unwrap())})
}

/// G06 a rolled-back transaction still consumes a sequence value (PostgreSQL); SQLite has none.
async fn g06(db: &Db) -> Value {
    let first = Thing::new().create(db).await.unwrap();
    let rolled: loco_orm::Result<()> = db
        .transaction(async |tx| {
            Thing::new().create(tx).await?;
            Err(loco_orm::Error::RolledBack)
        })
        .await;
    let _ = rolled;
    let third = Thing::new().create(db).await.unwrap();
    json!({"seqs": [first.seq, third.seq], "gap": third.seq.zip(first.seq).map(|(c, a)| c - a)})
}

/// G07 many rows at once: every omitted column takes its default (sequence values in order).
async fn g07(db: &Db) -> Value {
    let rows = Thing::query()
        .create_all(
            vec![
                Thing::new().set(Thing::label, "a"),
                Thing::new().set(Thing::label, "b"),
                Thing::new().set(Thing::label, "c"),
            ],
            db,
        )
        .await
        .unwrap();
    json!(rows.iter().map(view).collect::<Vec<_>>())
}

/// G08 NOT NULL: an explicit nil is refused (no Rust form), the column keeps its default otherwise.
async fn g08(db: &Db) -> Value {
    let r = raw::execute("insert into things (label) values (NULL)")
        .run(db)
        .await;
    json!({"null_label": outcome(r),
           "counts": raw::query::<(i64,)>("select count(*) from things where label = 'none'").one(db).await.unwrap().0 > 0,
           "n_a": {"n_a": "a NOT NULL column is a String in Rust: there is no nil to assign"}})
}
