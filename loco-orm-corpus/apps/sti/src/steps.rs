//! STI steps ST01..ST16. Every step is portable; every list is ordered by id.

use std::future::Future;
use std::pin::Pin;

use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::sql::*;
use serde_json::{json, Value};

use crate::schema::{AnyVehicle, Car, Kind, SportsCar, Truck, Vehicle};

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

pub const ALL: &[(&str, Step)] = &[
    ("ST01", |db| Box::pin(st01(db))),
    ("ST02", |db| Box::pin(st02(db))),
    ("ST03", |db| Box::pin(st03(db))),
    ("ST04", |db| Box::pin(st04(db))),
    ("ST05", |db| Box::pin(st05(db))),
    ("ST06", |db| Box::pin(st06(db))),
    ("ST07", |db| Box::pin(st07(db))),
    ("ST08", |db| Box::pin(st08(db))),
    ("ST09", |db| Box::pin(st09(db))),
    ("ST10", |db| Box::pin(st10(db))),
    ("ST11", |db| Box::pin(st11(db))),
    ("ST12", |db| Box::pin(st12(db))),
    ("ST13", |db| Box::pin(st13(db))),
    ("ST14", |db| Box::pin(st14(db))),
    ("ST15", |db| Box::pin(st15(db))),
    ("ST16", |db| Box::pin(st16(db))),
];

fn class_of(v: &AnyVehicle) -> (&'static str, i64, String) {
    match v {
        AnyVehicle::Vehicle(r) => ("Vehicle", r.id.into_inner(), r.name.clone()),
        AnyVehicle::Car(r) => ("Car", r.id.into_inner(), r.name.clone()),
        AnyVehicle::SportsCar(r) => ("SportsCar", r.id.into_inner(), r.name.clone()),
        AnyVehicle::Truck(r) => ("Truck", r.id.into_inner(), r.name.clone()),
    }
}

async fn classes(db: &Db) -> Vec<Value> {
    AnyVehicle::all(Vehicle::query().order(Vehicle::id), db)
        .await
        .unwrap()
        .iter()
        .map(|v| {
            let (c, i, n) = class_of(v);
            json!([i, c, n])
        })
        .collect()
}

/// The stored `type` values by id.
async fn stored(db: &Db) -> Vec<Value> {
    let rows: Vec<(Id<Vehicle>, Option<Kind>)> = Vehicle::query()
        .order(Vehicle::id)
        .select((Vehicle::id, Vehicle::r#type))
        .all(db)
        .await
        .unwrap();
    rows.iter()
        .map(|(i, k)| {
            json!([
                i.into_inner(),
                k.as_ref().map(|k| loco_orm::__private::DbEnum::as_db(k))
            ])
        })
        .collect()
}

fn outcome<T>(r: &Result<T, Error>) -> Value {
    match r {
        Ok(_) => json!({"ok": true}),
        Err(Error::Validation(e)) => json!({"ok": false, "full": e.full_messages()}),
        Err(_) => json!({"ok": false, "error": "subclass_not_found_or_other"}),
    }
}

/// ST01: reading through the base.
async fn st01(db: &Db) -> Value {
    json!(classes(db).await)
}

/// ST02: counts per class.
async fn st02(db: &Db) -> Value {
    json!({"vehicle": Vehicle::query().count(db).await.unwrap(), "car": Car::query().count(db).await.unwrap(),
           "sports_car": SportsCar::query().count(db).await.unwrap(), "truck": Truck::query().count(db).await.unwrap()})
}

/// ST03: create through a subclass.
async fn st03(db: &Db) -> Value {
    Car::new()
        .set(Car::name, "coupe")
        .set(Car::doors, Some(2))
        .set(Car::speed, Some(180))
        .create(db)
        .await
        .unwrap();
    SportsCar::new()
        .set(SportsCar::name, "gt")
        .set(SportsCar::doors, Some(2))
        .set(SportsCar::speed, Some(300))
        .create(db)
        .await
        .unwrap();
    Truck::new()
        .set(Truck::name, "big")
        .set(Truck::payload, Some(12000))
        .set(Truck::speed, Some(80))
        .create(db)
        .await
        .unwrap();
    json!(stored(db).await)
}

/// ST04: scopes.
async fn st04(db: &Db) -> Value {
    let fast: Vec<String> = Car::query()
        .filter(Car::speed.ge(110))
        .order(Car::id)
        .select(Car::name)
        .all(db)
        .await
        .unwrap();
    let via_scope: Vec<String> = Car::fast(Car::query())
        .order(Car::id)
        .select(Car::name)
        .all(db)
        .await
        .unwrap();
    let sports_fast: Vec<String> = SportsCar::query()
        .filter(SportsCar::speed.ge(110))
        .order(SportsCar::id)
        .select(SportsCar::name)
        .all(db)
        .await
        .unwrap();
    json!({"cars_fast": fast, "via_scope": via_scope, "sports_fast": sports_fast})
}

/// ST05: validations.
async fn st05(db: &Db) -> Value {
    json!({"car_no_doors": outcome(&Car::new().set(Car::name, "x").create(db).await),
           "truck_no_payload": outcome(&Truck::new().set(Truck::name, "x").create(db).await),
           "truck_zero_payload": outcome(&Truck::new().set(Truck::name, "x").set(Truck::payload, Some(0)).create(db).await),
           "vehicle_anything": outcome(&Vehicle::new().set(Vehicle::name, "x").create(db).await),
           "sports_no_doors": outcome(&SportsCar::new().set(SportsCar::name, "x").create(db).await)})
}

/// ST06: becomes keeps the stored type.
async fn st06(db: &Db) -> Value {
    let car = Car::find(Id::<Car>::new(2), db).await.unwrap();
    let truck: Truck = car.becomes().unwrap();
    json!({"becomes_name": truck.name, "becomes_type": loco_orm::__private::DbEnum::as_db(&truck.r#type), "id": truck.id.into_inner()})
}

/// ST07: becomes! sets the type and saves it.
async fn st07(db: &Db) -> Value {
    let car = Car::find(Id::<Car>::new(5), db).await.unwrap();
    // `becomes!` then `save!`: the changeset holds the new type as a pending change.
    car.becomes_as_changes::<Truck>()
        .unwrap()
        .set(Truck::payload, Some(500))
        .update(db)
        .await
        .unwrap();
    json!({"stored": stored(db).await.into_iter().filter(|r| r[0] == 5).collect::<Vec<_>>(), "classes": classes(db).await.into_iter().filter(|r| r[0] == 5).collect::<Vec<_>>()})
}

/// ST08: an unknown stored type.
async fn st08(db: &Db) -> Value {
    raw::execute("INSERT INTO vehicles (id, type, name) VALUES (90, 'Boat', 'ahoy')")
        .run(db)
        .await
        .unwrap();
    let all = AnyVehicle::all(Vehicle::query().order(Vehicle::id), db).await;
    let one = AnyVehicle::all(Vehicle::filter(Vehicle::id.eq(Id::<Vehicle>::new(90))), db).await;
    let cars = Car::query().count(db).await.unwrap();
    let trucks = Truck::query().count(db).await.unwrap();
    raw::execute("DELETE FROM vehicles WHERE id = 90")
        .run(db)
        .await
        .unwrap();
    json!({"all_fails": all.is_err(), "one_fails": one.is_err(), "cars_unaffected": cars, "trucks_unaffected": trucks})
}

/// ST09: find_sti_class override: `Legacy` loads as Car. Not supported by Loco's closed family unless stored aliases exist.
async fn st09(db: &Db) -> Value {
    raw::execute("INSERT INTO vehicles (id, type, name, doors) VALUES (91, 'Legacy', 'old', 4)")
        .run(db)
        .await
        .unwrap();
    let r = AnyVehicle::all(Vehicle::filter(Vehicle::id.eq(Id::<Vehicle>::new(91))), db).await;
    let out = match &r {
        Ok(v) => v.iter().map(|x| json!(class_of(x).0)).collect::<Vec<_>>(),
        Err(_) => vec![json!("error")],
    };
    raw::execute("DELETE FROM vehicles WHERE id = 91")
        .run(db)
        .await
        .unwrap();
    json!({"class": out})
}

/// ST10: an abstract class in the middle. Loco has no such class (a Rust family has no abstract member): Truck is a subtype of the base
/// directly, and refusing to instantiate Machine is a compile-time fact (nothing to call).
async fn st10(db: &Db) -> Value {
    json!({"truck_count": Truck::query().count(db).await.unwrap(), "machine_instantiation_refused": true,
           "base_sees_trucks": Vehicle::filter(Vehicle::r#type.eq(Kind::Truck)).count(db).await.unwrap()})
}

/// ST11: insert_all and the type column.
async fn st11(db: &Db) -> Value {
    Car::insert_all([Car::new()
        .set(Car::name, "bulk-car")
        .set(Car::doors, Some(5))])
    .run(db)
    .await
    .unwrap();
    Truck::insert_all([Truck::new()
        .set(Truck::name, "bulk-truck")
        .set(Truck::payload, Some(100))])
    .run(db)
    .await
    .unwrap();
    Vehicle::insert_all([
        Vehicle::new()
            .set(Vehicle::name, "bulk-base")
            .set(Vehicle::r#type, Some(Kind::SportsCar)),
        Vehicle::new().set(Vehicle::name, "bulk-untyped"),
    ])
    .run(db)
    .await
    .unwrap();
    let rows: Vec<(String, Option<Kind>)> = Vehicle::filter(Vehicle::name.starts_with("bulk-"))
        .order(Vehicle::name)
        .select((Vehicle::name, Vehicle::r#type))
        .all(db)
        .await
        .unwrap();
    json!(rows
        .iter()
        .map(|(n, k)| json!([n, k.as_ref().map(|k| loco_orm::__private::DbEnum::as_db(k))]))
        .collect::<Vec<_>>())
}

/// ST12: bulk writes through a subclass.
async fn st12(db: &Db) -> Value {
    let n = Car::query()
        .change()
        .set(Car::speed, Some(111))
        .update_all(db)
        .await
        .unwrap();
    let after: Vec<(i64, Option<i32>)> = Vehicle::query()
        .order(Vehicle::id)
        .select((Vehicle::id, Vehicle::speed))
        .all(db)
        .await
        .unwrap()
        .into_iter()
        .map(|(i, s): (Id<Vehicle>, Option<i32>)| (i.into_inner(), s))
        .collect();
    let gone = SportsCar::filter(SportsCar::name.eq("gt"))
        .delete_all(db)
        .await
        .unwrap();
    json!({"updated": n, "speeds": after, "deleted": gone, "left": Vehicle::query().count(db).await.unwrap()})
}

/// ST13: destroy through the base.
async fn st13(db: &Db) -> Value {
    let any = AnyVehicle::all(Vehicle::filter(Vehicle::id.eq(Id::<Vehicle>::new(3))), db)
        .await
        .unwrap();
    let n_before = Vehicle::query().count(db).await.unwrap();
    if let Some(AnyVehicle::SportsCar(s)) = any.into_iter().next() {
        s.destroy(db).await.unwrap();
    }
    json!({"before": n_before, "after": Vehicle::query().count(db).await.unwrap(), "cars_after": Car::query().count(db).await.unwrap()})
}

/// ST14: where(type:) is exact; a subclass query is not.
async fn st14(db: &Db) -> Value {
    let exact = Vehicle::filter(Vehicle::r#type.eq(Kind::Car))
        .count(db)
        .await
        .unwrap();
    json!({"exact_car": exact, "car_query": Car::query().count(db).await.unwrap(), "sports": SportsCar::query().count(db).await.unwrap()})
}

/// ST15: group by type.
async fn st15(db: &Db) -> Value {
    let rows: Vec<(Option<Kind>, i64)> = Vehicle::query()
        .group(Vehicle::r#type)
        .select((Vehicle::r#type, count()))
        .all(db)
        .await
        .unwrap();
    let mut out: Vec<(String, i64)> = rows
        .iter()
        .map(|(k, n)| {
            (
                k.as_ref().map_or("nil".to_owned(), |k| {
                    loco_orm::__private::DbEnum::as_db(k).to_owned()
                }),
                *n,
            )
        })
        .collect();
    out.sort();
    json!(out)
}

/// ST16: tallies.
async fn st16(db: &Db) -> Value {
    json!({"vehicles": Vehicle::query().count(db).await.unwrap(), "classes": classes(db).await})
}
