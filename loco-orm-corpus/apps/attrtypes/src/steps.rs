//! Attrtypes steps T01..T14 (D1909): custom attribute types (cast, serialize, deserialize, change detection),
//! registered types as Rust types, an attribute over a column of another type, virtual attributes.

use std::future::Future;
use std::pin::Pin;

use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::sql::{as_db, cast, typed_as};
use loco_orm::types::{Attr, IntegerAttr};
use serde_json::{json, Value};

use crate::schema::{CaselessAttr, CentsAttr, CsvAttr, Item};

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

macro_rules! steps {
    ($($id:literal => $f:ident),+ $(,)?) => {
        pub const ALL: &[(&str, Step)] = &[$(($id, |db| Box::pin($f(db)))),+];
    };
}

steps! {
    "T01" => t01, "T02" => t02, "T03" => t03, "T04" => t04, "T05" => t05, "T06" => t06,
    "T07" => t07, "T08" => t08, "T09" => t09, "T10" => t10, "T11" => t11, "T12" => t12,
    "T13" => t13, "T14" => t14,
}

fn iid(n: i64) -> Id<Item> {
    Id::from(n)
}

async fn find(n: i64, db: &Db) -> Item {
    Item::find(iid(n), db).await.unwrap()
}

async fn raw_text(id: i64, col: &str, db: &Db) -> Option<String> {
    let row: (Option<String>,) = raw::query(&format!(
        "SELECT CAST({col} AS TEXT) FROM items WHERE id = {id}"
    ))
    .one(db)
    .await
    .unwrap();
    row.0
}

fn cents(text: &str) -> Attr<CentsAttr> {
    Attr::<CentsAttr>::cast(text).unwrap().unwrap()
}

fn cv<T: loco_orm::types::AttributeType>(v: impl Into<loco_orm::types::AttributeInput>) -> Value
where
    T::Value: serde::Serialize,
{
    json!(Attr::<T>::cast(v).unwrap().map(|a| a.0))
}

/// T01 the types cast what is assigned. Rails `Type.lookup(:cents)` is the Rust type itself.
async fn t01(_db: &Db) -> Value {
    json!({
        "cents": [cv::<CentsAttr>("12.34"), cv::<CentsAttr>(" 5 "), cv::<CentsAttr>(7), cv::<CentsAttr>(Option::<String>::None)],
        "csv": [cv::<CsvAttr>("a,b"), cv::<CsvAttr>(""), cv::<CsvAttr>(Option::<String>::None)],
        "integer": [cv::<IntegerAttr<f64>>("1.9"), cv::<IntegerAttr<f64>>("7"), cv::<IntegerAttr<f64>>(2.7), cv::<IntegerAttr<f64>>(Option::<String>::None)],
    })
}

/// T02 serialize and deserialize.
async fn t02(_db: &Db) -> Value {
    use loco_orm::types::AttributeType;
    json!({
        "cents_out": CentsAttr::serialize(&cents("12.34").0),
        "cents_in": CentsAttr::deserialize(1234),
        "csv_out": CsvAttr::serialize(&vec!["a".to_owned(), "b".to_owned()]),
        "csv_in": CsvAttr::deserialize("a,b,c".to_owned()),
        "csv_in_empty": CsvAttr::deserialize(String::new()),
    })
}

/// T03 a row is read through the types, whole and plucked.
async fn t03(db: &Db) -> Value {
    let i = find(1, db).await;
    type Plucked = (
        Attr<CentsAttr>,
        Attr<CsvAttr>,
        Option<Attr<IntegerAttr<f64>>>,
    );
    let plucked: Vec<Plucked> = Item::query()
        .order(Item::id)
        .limit(3)
        .select((Item::price, Item::tags, Item::weight))
        .all(db)
        .await
        .unwrap();
    json!({
        "price": i.price.0, "tags": i.tags.0, "weight": i.weight.map(|w| w.0), "code": i.code.0,
        "plucked": plucked.into_iter().map(|(p, t, w)| json!([p.0, t.0, w.map(|w| w.0)])).collect::<Vec<_>>(),
    })
}

/// T04 a value assigned as user input is serialized into the column.
async fn t04(db: &Db) -> Value {
    let i = Item::new()
        .set(Item::price, cents("12.34"))
        .set(Item::tags, Attr::<CsvAttr>::cast("a,b").unwrap().unwrap())
        .set(
            Item::weight,
            Some(Attr::<IntegerAttr<f64>>::cast("2.7").unwrap().unwrap()),
        )
        .set(
            Item::code,
            Attr::<CaselessAttr>::cast("Zed").unwrap().unwrap(),
        )
        .create(db)
        .await
        .unwrap();
    let id = i.id.into_inner();
    json!({
        "id": id, "price": i.price.0, "stored_price": raw_text(id, "price", db).await,
        "stored_tags": raw_text(id, "tags", db).await, "stored_weight": raw_text(id, "weight", db).await,
        "weight": i.weight.map(|w| w.0), "reread": find(id, db).await.tags.0,
    })
}

async fn ids(q: Query<Item>, db: &Db) -> Vec<i64> {
    q.order(Item::id)
        .ids(db)
        .await
        .unwrap()
        .into_iter()
        .map(Id::into_inner)
        .collect()
}

/// T05 where values are cast and serialized by the attribute's type.
async fn t05(db: &Db) -> Value {
    let w = Attr::<IntegerAttr<f64>>::cast("2.7").unwrap().unwrap();
    json!({
        "string": ids(Item::filter(Item::price.eq(cents("12.34"))), db).await,
        "list": ids(Item::filter(Item::price.in_list([cents("5"), Attr(99)])), db).await,
        "csv": ids(Item::filter(Item::tags.eq(Attr::<CsvAttr>::cast("a,b").unwrap().unwrap())), db).await,
        "integer_on_float": ids(Item::filter(Item::weight.eq(w)), db).await,
    })
}

/// T06 an assignment that casts to the stored value is no change.
async fn t06(db: &Db) -> Value {
    let i = find(1, db).await;
    let same = i
        .change()
        .set(Item::price, cents("12.34"))
        .will_save_change_to(Item::price);
    let c = i.change().set(Item::price, cents("12.35"));
    let changes: Vec<Value> = c
        .changes()
        .iter()
        .map(|ch| {
            json!([
                ch.column().name(),
                ch.was(Item::price).map(|a| a.0),
                ch.now(Item::price).map(|a| a.0)
            ])
        })
        .collect();
    json!({"same": same, "different": c.will_save_change_to(Item::price), "changes": changes})
}

/// T07 `changed?` is the type's to decide (case-blind).
async fn t07(db: &Db) -> Value {
    let i = find(1, db).await;
    let blind = i
        .change()
        .set(
            Item::code,
            Attr::<CaselessAttr>::cast("ABC").unwrap().unwrap(),
        )
        .will_save_change_to(Item::code);
    let different = i
        .change()
        .set(
            Item::code,
            Attr::<CaselessAttr>::cast("xyz").unwrap().unwrap(),
        )
        .will_save_change_to(Item::code);
    json!({"blind": blind, "different": different})
}

/// T08 an edit of the value is a change (`changed_in_place?`: here copy, edit, set), saved with the record.
async fn t08(db: &Db) -> Value {
    let i = find(3, db).await;
    let mut edited = i.tags.0.clone();
    edited.push("y".to_owned());
    let c = i.change().set(Item::tags, Attr(edited));
    let detected = c.will_save_change_to(Item::tags);
    c.update(db).await.unwrap();
    json!({"detected": detected, "stored": raw_text(3, "tags", db).await, "reread": find(3, db).await.tags.0})
}

/// T09 an attribute over a column of another type: read and write.
async fn t09(db: &Db) -> Value {
    let i = find(2, db).await;
    let before = i.weight.as_ref().map(|w| w.0);
    i.change()
        .set(
            Item::weight,
            Some(Attr::<IntegerAttr<f64>>::cast("4.8").unwrap().unwrap()),
        )
        .update(db)
        .await
        .unwrap();
    let nil_cast = Attr::<IntegerAttr<f64>>::cast(Option::<String>::None)
        .unwrap()
        .map(|w| w.0);
    json!({
        "before": before, "after": find(2, db).await.weight.map(|w| w.0),
        "stored": raw_text(2, "weight", db).await, "nil_cast": nil_cast,
    })
}

/// T10 the default of an attribute goes through the type.
async fn t10(_db: &Db) -> Value {
    let n = Item::new();
    json!({
        "price": n.attribute(Item::price).map(|p| p.0),
        "tags": n.attribute(Item::tags).map(|t| t.0),
        "weight": n.attribute(Item::weight).map(|w| w.0),
        "code": n.attribute(Item::code).map(|c| c.0),
    })
}

/// T11 a virtual attribute: default, assignment, not stored, in attribute_names.
async fn t11(_db: &Db) -> Value {
    let n = Item::new();
    let default = n.attribute(Item::note);
    let assigned = Item::new()
        .set(Item::note, "5".to_owned())
        .attribute(Item::note);
    json!({
        "default": default, "assigned": assigned, "names": Item::attribute_names(),
        "in_attributes": Item::attribute_names().contains(&"note"),
    })
}

/// T12 a virtual attribute named in where is a column that is not there: the database refuses the statement
/// (Rails `StatementInvalid`).
async fn t12(db: &Db) -> Value {
    match Item::filter(Item::note.eq("x")).all(db).await {
        Ok(_) => json!("no error"),
        Err(_) => json!("statement_invalid"),
    }
}

/// T13 plucked expressions typed by the attribute of the same name.
async fn t13(db: &Db) -> Value {
    let doubled = || as_db::<CentsAttr, _>(Item::price) * 2;
    let cents: Vec<Attr<CentsAttr>> = Item::query()
        .order(Item::id)
        .limit(2)
        .select(typed_as::<CentsAttr, _>(doubled()))
        .all(db)
        .await
        .unwrap();
    let as_text: Vec<String> = Item::query()
        .order(Item::id)
        .limit(2)
        .select(cast::<String, _>(doubled()))
        .all(db)
        .await
        .unwrap();
    let untyped: Vec<i64> = Item::query()
        .order(Item::id)
        .limit(2)
        .select(doubled())
        .all(db)
        .await
        .unwrap();
    json!({
        "cents": cents.into_iter().map(|c| c.0).collect::<Vec<_>>(),
        "virtual_string": as_text,
        "untyped": untyped,
    })
}

/// T14 a select alias typed by an attribute of its name.
async fn t14(db: &Db) -> Value {
    let (price, note): (Attr<CentsAttr>, String) = Item::query()
        .order(Item::id)
        .select((
            typed_as::<CentsAttr, _>(as_db::<CentsAttr, _>(Item::price) * 2),
            cast::<String, _>(as_db::<CentsAttr, _>(Item::price)),
        ))
        .first(db)
        .await
        .unwrap()
        .unwrap();
    json!({"price": price.0, "note": note})
}
