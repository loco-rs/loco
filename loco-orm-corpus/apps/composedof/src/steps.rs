//! Workload steps V01..V09.

use std::future::Future;
use std::pin::Pin;

use loco_orm::prelude::*;
use loco_orm::types::Attr;
use loco_orm::Composed;
use serde_json::{json, Value};

use crate::schema::{Address, Customer, Gps, GpsType, Money};

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

macro_rules! steps {
    ($($id:literal => $f:ident),+ $(,)?) => {
        pub const ALL: &[(&str, Step)] = &[$(($id, |db| Box::pin($f(db)))),+];
    };
}

steps! {
    "V01" => v01, "V02" => v02, "V03" => v03, "V04" => v04, "V05" => v05,
    "V06" => v06, "V07" => v07, "V08" => v08, "V09" => v09,
}

fn money(m: Option<Money>) -> Value {
    m.map_or(
        Value::Null,
        |m| json!({"cents": m.cents, "currency": m.currency}),
    )
}
fn addr(a: Option<Address>) -> Value {
    a.map_or(Value::Null, |a| json!({"street": a.street, "city": a.city}))
}

async fn by_name(db: &Db, name: &str) -> Customer {
    Customer::filter(Customer::name.eq(name))
        .first(db)
        .await
        .unwrap()
        .unwrap()
}
async fn reread(db: &Db, c: &Customer) -> Customer {
    Customer::find(Id::new(*c.id.get()), db).await.unwrap()
}

/// The mapped columns as `select_rows` reads them.
async fn raw(db: &Db, id: i64) -> Vec<Value> {
    let r = raw::query::<(Option<i64>, Option<String>, Option<String>, Option<String>, Option<String>)>(&format!(
        "select balance_cents, balance_currency, address_street, address_city, location from customers where id = {id}"
    ))
    .one(db)
    .await
    .unwrap();
    vec![json!(r.0), json!(r.1), json!(r.2), json!(r.3), json!(r.4)]
}

async fn names(db: &Db, cond: Cond<Customer>) -> Value {
    json!(Customer::filter(cond)
        .order(Customer::id)
        .select(Customer::name)
        .all(db)
        .await
        .unwrap())
}

/// V01 reading.
async fn v01(db: &Db) -> Value {
    let rows = Customer::query()
        .order(Customer::id)
        .limit(4)
        .all(db)
        .await
        .unwrap();
    json!(rows
        .iter()
        .map(|c| json!({"id": c.id.get(), "balance": money(Money::compose(c)), "address": addr(Address::compose(c))}))
        .collect::<Vec<_>>())
}

/// V02 the constructor.
async fn v02(db: &Db) -> Value {
    let bob = by_name(db, "bob").await;
    let cat = by_name(db, "cat").await;
    json!({"bob_raw": raw(db, *bob.id.get()).await[0..2], "bob": money(Money::compose(&bob)),
           "cat_raw": raw(db, *cat.id.get()).await[2..4], "cat": addr(Address::compose(&cat))})
}

/// V03 assigning a value object.
async fn v03(db: &Db) -> Value {
    let c = by_name(db, "bob").await;
    let change = c
        .change()
        .compose(&Money {
            cents: 900,
            currency: "GBP".into(),
        })
        .compose(&Address {
            street: Some("elm".into()),
            city: Some("rome".into()),
        });
    let mut changed: Vec<&str> = [
        (
            "address_city",
            change.will_save_change_to(Customer::address_city),
        ),
        (
            "address_street",
            change.will_save_change_to(Customer::address_street),
        ),
        (
            "balance_cents",
            change.will_save_change_to(Customer::balance_cents),
        ),
        (
            "balance_currency",
            change.will_save_change_to(Customer::balance_currency),
        ),
        ("location", change.will_save_change_to(Customer::location)),
        ("name", change.will_save_change_to(Customer::name)),
    ]
    .into_iter()
    .filter_map(|(n, on)| on.then_some(n))
    .collect();
    changed.sort_unstable();
    let saved = change.update(db).await.unwrap();
    let again = reread(db, &saved).await;
    json!({"changed": changed, "raw": raw(db, *saved.id.get()).await,
           "balance": money(Money::compose(&again)), "address": addr(Address::compose(&again))})
}

/// V04 nil to an `allow_nil` aggregate.
async fn v04(db: &Db) -> Value {
    let c = by_name(db, "bob").await;
    let change = c.change().compose_none::<Address>();
    let after_assign = addr(change.composed::<Address>());
    let saved = change.update(db).await.unwrap();
    json!({"after_assign": after_assign, "raw": raw(db, *saved.id.get()).await,
           "reread": addr(Address::compose(&reread(db, &saved).await))})
}

/// V05 the converter.
async fn v05(db: &Db) -> Value {
    let c = by_name(db, "cat").await;
    let saved = c
        .change()
        .compose_from::<Money, _>(12.5_f64)
        .compose_from::<Address, _>("oak street, lima")
        .update(db)
        .await
        .unwrap();
    let again = reread(db, &saved).await;
    json!({"balance": money(Money::compose(&again)), "address": addr(Address::compose(&again)),
           "raw": raw(db, *saved.id.get()).await})
}

/// V06 `where` with a value object, a list of them and nil.
async fn v06(db: &Db) -> Value {
    let a = Address {
        street: Some("main".into()),
        city: Some("paris".into()),
    };
    let b = Address {
        street: Some("elm".into()),
        city: Some("rome".into()),
    };
    let usd = Money {
        cents: 1250,
        currency: "USD".into(),
    };
    let gbp = Money {
        cents: 900,
        currency: "GBP".into(),
    };
    json!({
        "balance": names(db, usd.matches()).await,
        "balances": names(db, Cond::any_of([&usd, &gbp].map(Composed::matches))).await,
        "address": names(db, a.matches()).await,
        "addresses": names(db, Cond::any_of([&a, &b].map(Composed::matches))).await,
        "nil": names(db, Address::blank()).await,
        "none": names(db, Cond::any_of(Vec::<Cond<Customer>>::new())).await,
    })
}

/// V07 value objects are immutable: a copy can change, the record does not.
async fn v07(db: &Db) -> Value {
    let c = by_name(db, "ann").await;
    let a = Address::compose(&c).unwrap();
    let mut copy = a.clone();
    copy.street = Some("x".into());
    json!({"attempt_refused": true, "equal": a == Address { street: Some("main".into()), city: Some("paris".into()) },
           "same_read": Address::compose(&c) == Address::compose(&c), "changed": false,
           "raw": raw(db, *c.id.get()).await})
}

/// V08 several rows at once.
async fn v08(db: &Db) -> Value {
    let yen = Money {
        cents: 1,
        currency: "JPY".into(),
    };
    Customer::filter(Customer::name.in_list(["ann", "cat"].map(String::from)))
        .change()
        .compose(&yen)
        .update_all(db)
        .await
        .unwrap();
    let rows = Customer::filter(Customer::name.in_list(["ann", "cat"].map(String::from)))
        .order(Customer::id)
        .all(db)
        .await
        .unwrap();
    let mut out = Vec::new();
    for c in rows {
        out.push(json!([
            c.name,
            money(Money::compose(&c)),
            raw(db, *c.id.get()).await[0..2]
        ]));
    }
    json!(out)
}

/// V09 the attribute API: `Attr<GpsType>` casts a struct to a text column.
async fn v09(db: &Db) -> Value {
    let ann = by_name(db, "ann").await;
    let ann = ann
        .change()
        .set(
            Customer::location,
            Attr::<GpsType>(Gps { lat: 1.5, lon: 2.5 }),
        )
        .update(db)
        .await
        .unwrap();
    let cat = by_name(db, "cat").await;
    let cast = Attr::<GpsType>::cast("3,4").unwrap().unwrap();
    let change = cat.change().set(Customer::location, cast);
    let changed = change.has_changes_to_save();
    let cat = change.update(db).await.unwrap();
    let again = reread(db, &cat).await;
    let same = again
        .clone()
        .change()
        .set(
            Customer::location,
            Attr::<GpsType>(Gps { lat: 3.0, lon: 4.0 }),
        )
        .has_changes_to_save();
    let gps = |c: &Customer| c.location.as_ref().map(|l| json!([l.0.lat, l.0.lon]));
    json!({"ann": gps(&reread(db, &ann).await), "raw_ann": raw(db, *ann.id.get()).await[4],
           "cat": gps(&again), "changed": changed, "raw_cat": raw(db, *cat.id.get()).await[4],
           "where": names(db, Customer::location.eq(Attr::<GpsType>(Gps { lat: 1.5, lon: 2.5 }))).await,
           "nil": names(db, Customer::location.is_null()).await, "unchanged": same})
}
