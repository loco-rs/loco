//! Insertallx2 steps X01..X12 (D2005): `insert_all!` / `upsert_all` errors (RecordNotUnique, NotNull, an empty
//! list), `returning`, `unique_by` a partial index, `record_timestamps: false`, defaults, `on_duplicate`.

use std::future::Future;
use std::pin::Pin;

use loco_orm::excluded;
use loco_orm::prelude::*;
use serde_json::{json, Value};

use crate::schema::{Item, Stamped};

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

macro_rules! steps {
    ($($id:literal => $f:ident),+ $(,)?) => {
        pub const ALL: &[(&str, Step)] = &[$(($id, |db| Box::pin($f(db)))),+];
    };
}

steps! {
    "X01" => x01, "X02" => x02, "X03" => x03, "X04" => x04, "X05" => x05, "X06" => x06,
    "X07" => x07, "X08" => x08, "X09" => x09, "X10" => x10, "X11" => x11, "X12" => x12,
}

fn item(sku: &str, code: &str, qty: i32) -> impl loco_orm::write::NewRow<Item> {
    Item::new()
        .set(Item::sku, Some(sku.to_owned()))
        .set(Item::code, code)
        .set(Item::qty, qty)
        .set(Item::active, true)
}

fn rails_class(e: &Error) -> &'static str {
    match e {
        Error::UniqueViolation(_) => "RecordNotUnique",
        Error::NotNullViolation(_) => "NotNullViolation",
        _ => "other",
    }
}

async fn table(db: &Db) -> Value {
    let rows = Item::query().order(Item::id).all(db).await.unwrap();
    json!(rows
        .iter()
        .map(|r| json!([r.id.into_inner(), r.sku, r.code, r.qty, r.active]))
        .collect::<Vec<_>>())
}

/// X01 `insert_all!` with a duplicate unique `code`: RecordNotUnique, and nothing is written.
async fn x01(db: &Db) -> Value {
    let r = Item::insert_all([item("n1", "c10", 1), item("n2", "c1", 2)])
        .run(db)
        .await;
    json!({"error": r.err().as_ref().map(rails_class), "table": table(db).await})
}

/// X02 `insert_all` (skip duplicates) answers only the rows it inserted.
async fn x02(db: &Db) -> Value {
    let keys = Item::insert_all([
        item("n1", "c10", 1),
        item("n2", "c1", 2),
        item("n3", "c11", 3),
    ])
    .on_conflict_ignore()
    .returning_keys(db)
    .await
    .unwrap();
    json!({"ids": keys.into_iter().map(Id::into_inner).collect::<Vec<_>>(), "table": table(db).await})
}

/// X03 `insert_all!(returning: [:id, :sku])`.
async fn x03(db: &Db) -> Value {
    let rows = Item::insert_all([item("r1", "c20", 7), item("r2", "c21", 8)])
        .returning(db)
        .await
        .unwrap();
    json!(rows
        .iter()
        .map(|r| json!([r.id.into_inner(), r.sku, r.qty]))
        .collect::<Vec<_>>())
}

/// X04 an empty list is refused (Rails: ArgumentError "Empty list of attributes passed").
async fn x04(db: &Db) -> Value {
    let r = Item::insert_all(
        vec![item("a", "b", 1)]
            .into_iter()
            .take(0)
            .collect::<Vec<_>>(),
    )
    .run(db)
    .await;
    json!({"refused": r.is_err(), "count": Item::query().count(db).await.unwrap()})
}

/// X05 `upsert_all(unique_by:)` a partial unique index: the conflict only applies to active rows.
async fn x05(db: &Db) -> Value {
    Item::upsert_all([item("s1", "c30", 40), item("s9", "c31", 41)])
        .on_conflict(Item::sku)
        .target_where_sql("active")
        .update((Item::qty,))
        .run(db)
        .await
        .unwrap();
    table(db).await
}

/// X06 `upsert_all(unique_by:)` on the unique `code`, updating every other column, answering the rows.
async fn x06(db: &Db) -> Value {
    let rows = Item::upsert_all([item("u1", "c1", 90), item("u2", "c40", 91)])
        .on_conflict(Item::code)
        .update_all_columns()
        .returning(db)
        .await
        .unwrap();
    json!(rows
        .iter()
        .map(|r| json!([r.code, r.sku, r.qty]))
        .collect::<Vec<_>>())
}

/// X07 `upsert_all(on_duplicate:)` with a computed update.
async fn x07(db: &Db) -> Value {
    Item::upsert_all([item("w1", "c2", 10)])
        .on_conflict(Item::code)
        .set(Item::qty, Item::qty + excluded(Item::qty))
        .run(db)
        .await
        .unwrap();
    let c2 = Item::filter(Item::code.eq("c2"))
        .first(db)
        .await
        .unwrap()
        .unwrap();
    json!([c2.qty, c2.sku])
}

/// X08 a row that leaves a NOT NULL column out: NotNullViolation, nothing written.
async fn x08(db: &Db) -> Value {
    let before = Item::query().count(db).await.unwrap();
    // A row that leaves a required column out does not compile; the database's refusal is read by SQL.
    let r = loco_orm::raw::execute("INSERT INTO items (sku) VALUES ('x')")
        .run(db)
        .await;
    json!({"error": r.err().as_ref().map(rails_class), "added": Item::query().count(db).await.unwrap() - before})
}

/// X09 columns the rows leave out take the column default.
async fn x09(db: &Db) -> Value {
    let keys = Item::insert_all([
        Item::new().set(Item::code, "c50"),
        Item::new().set(Item::code, "c51"),
    ])
    .returning_keys(db)
    .await
    .unwrap();
    let rows = Item::filter(Item::id.in_list(keys))
        .order(Item::id)
        .all(db)
        .await
        .unwrap();
    json!(rows
        .iter()
        .map(|r| json!([r.sku, r.qty, r.active]))
        .collect::<Vec<_>>())
}

/// X10 `insert_all` without `returning` answers the count.
async fn x10(db: &Db) -> Value {
    let n = Item::insert_all([
        item("z1", "c60", 1),
        item("z2", "c61", 2),
        item("z3", "c62", 3),
    ])
    .run(db)
    .await
    .unwrap();
    json!(n)
}

/// X11 `record_timestamps: false` keeps the stamps the rows give; `true` stamps them.
async fn x11(db: &Db) -> Value {
    let given = chrono::DateTime::from_timestamp(1_700_000_000, 0).unwrap();
    Stamped::insert_all([Stamped::new()
        .set(Stamped::name, "kept")
        .set(Stamped::created_at, given)
        .set(Stamped::updated_at, given)])
    .record_timestamps(false)
    .run(db)
    .await
    .unwrap();
    Stamped::insert_all([Stamped::new()
        .set(Stamped::name, "stamped")
        .set(Stamped::created_at, given)
        .set(Stamped::updated_at, given)])
    .run(db)
    .await
    .unwrap();
    let kept = Stamped::filter(Stamped::name.eq("kept"))
        .first(db)
        .await
        .unwrap()
        .unwrap();
    let stamped = Stamped::filter(Stamped::name.eq("stamped"))
        .first(db)
        .await
        .unwrap()
        .unwrap();
    json!({"kept": kept.created_at == given && kept.updated_at == given, "stamped_moved": stamped.created_at != given})
}

/// X12 `upsert_all` with `record_timestamps: false` on a conflict leaves `updated_at` as given.
async fn x12(db: &Db) -> Value {
    let given = chrono::DateTime::from_timestamp(1_600_000_000, 0).unwrap();
    Stamped::upsert_all([Stamped::new()
        .set(Stamped::name, "kept")
        .set(Stamped::created_at, given)
        .set(Stamped::updated_at, given)])
    .on_conflict(Stamped::name)
    .update_all_columns()
    .record_timestamps(false)
    .run(db)
    .await
    .unwrap();
    let kept = Stamped::filter(Stamped::name.eq("kept"))
        .first(db)
        .await
        .unwrap()
        .unwrap();
    json!({"updated_kept": kept.updated_at == given, "created_kept": kept.created_at == given})
}
