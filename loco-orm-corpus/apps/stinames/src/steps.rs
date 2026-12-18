//! Stinames steps I01..I14 (D2002): STI with a custom inheritance column, an overridden sti_name, a legacy
//! stored name, full and demodulized class names, `becomes` / `becomes!`, associations to a subtype, and a
//! stored name no class answers to.

use std::future::Future;
use std::pin::Pin;

use loco_orm::prelude::*;
use loco_orm::raw;
use serde_json::{json, Value};

use crate::schema::{AnyVehicle, Boat, Car, Kind, Owner, SportsCar, Truck, Vehicle};

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

macro_rules! steps {
    ($($id:literal => $f:ident),+ $(,)?) => {
        pub const ALL: &[(&str, Step)] = &[$(($id, |db| Box::pin($f(db)))),+];
    };
}

steps! {
    "I01" => i01, "I02" => i02, "I03" => i03, "I04" => i04, "I05" => i05, "I06" => i06,
    "I07" => i07, "I08" => i08, "I09" => i09, "I10" => i10, "I11" => i11, "I12" => i12,
    "I13" => i13, "I14" => i14,
}

fn class_of(v: &AnyVehicle) -> (i64, &'static str) {
    match v {
        AnyVehicle::Vehicle(r) => (r.id.into_inner(), "Vehicle"),
        AnyVehicle::Car(r) => (r.id.into_inner(), "Car"),
        AnyVehicle::Truck(r) => (r.id.into_inner(), "Truck"),
        AnyVehicle::SportsCar(r) => (r.id.into_inner(), "SportsCar"),
        AnyVehicle::Boat(r) => (r.id.into_inner(), "Boat"),
    }
}

async fn raw_kind(id: i64, db: &Db) -> Option<String> {
    let r: (Option<String>,) = raw::query(&format!("SELECT kind FROM vehicles WHERE id = {id}"))
        .one(db)
        .await
        .unwrap();
    r.0
}

fn nums<M>(ids: Vec<Id<M>>) -> Vec<i64> {
    ids.into_iter().map(Id::into_inner).collect()
}

/// I01 the base reads every row as its class: the legacy name is a `Car`, `Sports` a `SportsCar`.
async fn i01(db: &Db) -> Value {
    let mut all = AnyVehicle::all(Vehicle::query(), db).await.unwrap();
    all.sort_by_key(|v| class_of(v).0);
    json!(all
        .iter()
        .map(|v| json!([class_of(v).0, class_of(v).1]))
        .collect::<Vec<_>>())
}

/// I02 a subclass reads its own stored name and its descendants'; not the legacy one.
async fn i02(db: &Db) -> Value {
    json!(nums(Car::query().order(Car::id).ids(db).await.unwrap()))
}

/// I03 the other subclasses, and the base rows.
async fn i03(db: &Db) -> Value {
    json!({
        "sports": nums(SportsCar::query().order(SportsCar::id).ids(db).await.unwrap()),
        "truck": nums(Truck::query().order(Truck::id).ids(db).await.unwrap()),
        "boat": nums(Boat::query().order(Boat::id).ids(db).await.unwrap()),
        "base_rows": nums(Vehicle::filter(Vehicle::kind.is_null()).order(Vehicle::id).ids(db).await.unwrap()),
    })
}

/// I04 a create writes the class's own stored name.
async fn i04(db: &Db) -> Value {
    let car = Car::new()
        .set(Car::name, "new car")
        .set(Car::wheels, 4)
        .create(db)
        .await
        .unwrap();
    let sports = SportsCar::new()
        .set(SportsCar::name, "new sports")
        .set(SportsCar::wheels, 4)
        .create(db)
        .await
        .unwrap();
    let boat = Boat::new()
        .set(Boat::name, "new boat")
        .set(Boat::wheels, 0)
        .create(db)
        .await
        .unwrap();
    let truck = Truck::new()
        .set(Truck::name, "new truck")
        .set(Truck::wheels, 8)
        .create(db)
        .await
        .unwrap();
    let mut out = serde_json::Map::new();
    for (label, id) in [
        ("car", car.id.into_inner()),
        ("sports", sports.id.into_inner()),
        ("boat", boat.id.into_inner()),
        ("truck", truck.id.into_inner()),
    ] {
        out.insert(label.to_owned(), json!(raw_kind(id, db).await));
    }
    Value::Object(out)
}

/// I05 `find` through a class that does and does not cover the row.
async fn i05(db: &Db) -> Value {
    let sports_as_car = Car::find(Id::from(4), db).await.unwrap().id.into_inner();
    let truck_for_car = Truck::find(Id::from(2), db).await.err().map(|e| e.label());
    let legacy_as_car = Car::find(Id::from(5), db).await.err().map(|e| e.label());
    let legacy_from_base = match Vehicle::find(Id::from(5), db).await {
        Ok(v) => Some(v.id.into_inner()),
        Err(_) => None,
    };
    json!({"sports_as_car": sports_as_car, "truck_for_car": truck_for_car, "legacy_as_car": legacy_as_car, "legacy_from_base": legacy_from_base})
}

/// I06 `becomes` keeps the stored name; `becomes!` changes it, and a save writes it.
async fn i06(db: &Db) -> Value {
    let car = Car::find(Id::from(6), db).await.unwrap();
    let kept: Truck = car.becomes().unwrap();
    let as_truck = car.becomes_as_changes::<Truck>().unwrap();
    let before = raw_kind(6, db).await;
    as_truck
        .set(Truck::name, "coupe-t")
        .update(db)
        .await
        .unwrap();
    json!({
        "becomes_kind": match kept.kind {
            Kind::Car => "Fleet::Car",
            Kind::Truck => "Fleet::Truck",
            Kind::SportsCar => "Sports",
            Kind::Boat => "Boat",
        },
        "before": before,
        "after_becomes_bang_save": raw_kind(6, db).await,
        "as_truck_name": Truck::find(Id::from(6), db).await.unwrap().name,
    })
}

/// I07 an association to a subtype: the join carries the type condition.
async fn i07(db: &Db) -> Value {
    let rows: Vec<(String, String)> = Owner::query()
        .joins(Owner::cars)
        .order((Owner::id, Car::id))
        .select((Owner::name, Car::name))
        .all(db)
        .await
        .unwrap();
    let owner = Owner::find(Id::from(1), db).await.unwrap();
    let cars: Vec<Car> = owner
        .related(Owner::cars)
        .order(Car::id)
        .all(db)
        .await
        .unwrap();
    json!({"join": rows, "related": cars.iter().map(|c| c.id.into_inner()).collect::<Vec<_>>()})
}

/// I08 conditions and bulk writes through a subclass touch its rows only.
async fn i08(db: &Db) -> Value {
    let four = Car::filter(Car::wheels.eq(4)).count(db).await.unwrap();
    let exists = Car::filter(Car::name.eq("hauler"))
        .exists(db)
        .await
        .unwrap();
    let changed = Car::filter(Car::wheels.eq(4))
        .change()
        .set(Car::wheels, 5)
        .update_all(db)
        .await
        .unwrap();
    let still_four: Vec<i64> = nums(
        Vehicle::filter(Vehicle::wheels.eq(4))
            .order(Vehicle::id)
            .ids(db)
            .await
            .unwrap(),
    );
    json!({"four": four, "exists": exists, "changed": changed, "still_four": still_four})
}

/// I09 `unscoped` keeps the type condition.
async fn i09(db: &Db) -> Value {
    json!({
        "car": Car::unscoped().count(db).await.unwrap(),
        "truck": Truck::unscoped().count(db).await.unwrap(),
    })
}

/// I10 deleting through a subclass.
async fn i10(db: &Db) -> Value {
    let boats = Boat::query().delete_all(db).await.unwrap();
    let all: Vec<i64> = nums(Vehicle::query().order(Vehicle::id).ids(db).await.unwrap());
    json!({"boats": boats, "left": all.len()})
}

/// I11 a record found through a subclass deletes its row.
async fn i11(db: &Db) -> Value {
    let car = Car::find(Id::from(2), db).await.unwrap();
    car.destroy(db).await.unwrap();
    json!(nums(Car::query().order(Car::id).ids(db).await.unwrap()))
}

/// I12 a stored name changed under a loaded class: the row leaves the class.
async fn i12(db: &Db) -> Value {
    raw::execute("UPDATE vehicles SET kind = 'Fleet::Truck' WHERE id = 6")
        .run(db)
        .await
        .unwrap();
    json!({
        "cars": nums(Car::query().order(Car::id).ids(db).await.unwrap()),
        "trucks": nums(Truck::query().order(Truck::id).ids(db).await.unwrap()),
    })
}

/// I13 a stored name no class answers to: the base cannot instantiate it; subclasses never select it.
async fn i13(db: &Db) -> Value {
    raw::execute("INSERT INTO vehicles (kind, name, wheels) VALUES ('Mystery', 'ghost', 0)")
        .run(db)
        .await
        .unwrap();
    let from_base = Vehicle::query().order(Vehicle::id).all(db).await.is_err();
    let cars_ok = Car::query().all(db).await.is_ok();
    raw::execute("DELETE FROM vehicles WHERE kind = 'Mystery'")
        .run(db)
        .await
        .unwrap();
    json!({"base_fails": from_base, "cars_ok": cars_ok})
}

/// I14 rows per stored name.
async fn i14(db: &Db) -> Value {
    let rows: Vec<(Option<String>, i64)> =
        raw::query("SELECT kind, COUNT(*) FROM vehicles GROUP BY kind ORDER BY kind")
            .all(db)
            .await
            .unwrap();
    json!(rows)
}
