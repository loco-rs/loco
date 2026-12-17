//! Workload steps for the `stiassoc` app.

use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::AtomicBool;

use loco_orm::prelude::*;
use serde_json::{json, Value};

use crate::schema::{Animal, Cat, Dog, Keeper, Toy};

pub static PG: AtomicBool = AtomicBool::new(false);
pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

pub const ALL: &[(&str, Step)] = &[
    ("S01", |db| Box::pin(s01(db))),
    ("S02", |db| Box::pin(s02(db))),
    ("S03", |db| Box::pin(s03(db))),
    ("S04", |db| Box::pin(s04(db))),
    ("S05", |db| Box::pin(s05(db))),
    ("S06", |db| Box::pin(s06(db))),
    ("S07", |db| Box::pin(s07(db))),
];

fn kind_of(a: &Animal) -> Value {
    json!(a.kind.map(|k| format!("{k:?}")))
}

async fn animal_rows(db: &Db) -> Value {
    let rows = loco_orm::raw::query::<(i64, Option<String>, String, Option<i64>)>(
        "SELECT id, kind, name, keeper_id FROM animals ORDER BY id",
    )
    .all(db)
    .await
    .unwrap();
    json!(rows)
}

async fn toy_rows(db: &Db) -> Value {
    let rows = loco_orm::raw::query::<(i64, String, String, i64)>(
        "SELECT id, name, owner_type, owner_id FROM toys ORDER BY id",
    )
    .all(db)
    .await
    .unwrap();
    json!(rows)
}

async fn s01(db: &Db) -> Value {
    let k = Keeper::find(Id::new(1), db).await.unwrap();
    let animals = k
        .related(Keeper::animals)
        .order(Animal::id)
        .all(db)
        .await
        .unwrap();
    let dogs = k
        .related(Keeper::dogs)
        .order(Dog::id)
        .all(db)
        .await
        .unwrap();
    let cats = k
        .related(Keeper::cats)
        .order(Cat::id)
        .all(db)
        .await
        .unwrap();
    json!({
        "animals": animals.iter().map(|a| a.id.into_inner()).collect::<Vec<_>>(),
        "dogs": dogs.iter().map(|a| a.id.into_inner()).collect::<Vec<_>>(),
        "cats": cats.iter().map(|a| a.id.into_inner()).collect::<Vec<_>>(),
        "toys": Toy::query().count(db).await.unwrap(),
    })
}

/// S02 preload across subclasses: `Keeper.includes(:animals, :dogs, :cats)`, each animal as its subclass.
async fn s02(db: &Db) -> Value {
    let keepers = Keeper::query()
        .includes(Keeper::animals)
        .includes(Keeper::dogs)
        .includes(Keeper::cats)
        .order(Keeper::id)
        .all(db)
        .await
        .unwrap();
    json!(keepers
        .iter()
        .map(|k| json!({
            "keeper": k.id.into_inner(),
            "animals": k.animals().iter().map(|a| json!([a.id.into_inner(), kind_of(a)])).collect::<Vec<_>>(),
            "dogs": k.dogs().iter().map(|d| d.id.into_inner()).collect::<Vec<_>>(),
            "cats": k.cats().iter().map(|c| c.id.into_inner()).collect::<Vec<_>>(),
        }))
        .collect::<Vec<_>>())
}

/// S03 a polymorphic reference to the STI base: the owner type column holds the base class name.
async fn s03(db: &Db) -> Value {
    let before = toy_rows(db).await;
    let toys = Toy::query().order(Toy::id).all(db).await.unwrap();
    let made = Toy::new()
        .set(Toy::name, "new")
        .set_morph(Toy::owner, Id::<Animal>::new(2))
        .create(db)
        .await
        .unwrap();
    let rex = Animal::find(Id::new(1), db).await.unwrap();
    let own: Vec<i64> = rex
        .related(Animal::toys)
        .order(Toy::id)
        .all(db)
        .await
        .unwrap()
        .iter()
        .map(|t| t.id.into_inner())
        .collect();
    json!({"before": before, "toys": toys.len(), "made": made.id.into_inner(), "after": toy_rows(db).await, "rex_toys": own})
}

/// S04 has_many through an STI model: `keeper.bones` through `dogs`.
async fn s04(db: &Db) -> Value {
    let k1 = Keeper::find(Id::new(1), db).await.unwrap();
    let k2 = Keeper::find(Id::new(2), db).await.unwrap();
    let k3 = Keeper::find(Id::new(3), db).await.unwrap();
    let ids =
        |rows: Vec<crate::schema::Bone>| rows.iter().map(|b| b.id.into_inner()).collect::<Vec<_>>();
    let loaded = Keeper::query()
        .includes(Keeper::bones)
        .order(Keeper::id)
        .all(db)
        .await
        .unwrap();
    json!({
        "k1": ids(k1.related_through(Keeper::bones).order(crate::schema::Bone::id).all(db).await.unwrap()),
        "k2": ids(k2.related_through(Keeper::bones).order(crate::schema::Bone::id).all(db).await.unwrap()),
        "k3": ids(k3.related_through(Keeper::bones).order(crate::schema::Bone::id).all(db).await.unwrap()),
        "preloaded": loaded.iter().map(|k| json!([k.id.into_inner(), k.bones().iter().map(|b| b.id.into_inner()).collect::<Vec<_>>()])).collect::<Vec<_>>(),
    })
}

/// S05 writes through the associations: the discriminator and the key are set by the association.
async fn s05(db: &Db) -> Value {
    let k3 = Keeper::find(Id::new(3), db).await.unwrap();
    k3.assoc(Keeper::dogs)
        .create(Dog::new().set(Dog::name, "new dog"), db)
        .await
        .unwrap();
    k3.assoc(Keeper::cats)
        .create(Cat::new().set(Cat::name, "new cat"), db)
        .await
        .unwrap();
    k3.assoc(Keeper::animals)
        .create(Animal::new().set(Animal::name, "new base"), db)
        .await
        .unwrap();
    json!({
        "rows": animal_rows(db).await,
        "dogs": k3.related(Keeper::dogs).count(db).await.unwrap(),
        "cats": k3.related(Keeper::cats).count(db).await.unwrap(),
        "animals": k3.related(Keeper::animals).count(db).await.unwrap(),
    })
}

/// S06 joins across STI links: only the links' own kinds are joined.
async fn s06(db: &Db) -> Value {
    let with_dogs = Keeper::query().joins(Keeper::dogs).count(db).await.unwrap();
    let with_cats = Keeper::query().joins(Keeper::cats).count(db).await.unwrap();
    let with_animals = Keeper::query()
        .joins(Keeper::animals)
        .count(db)
        .await
        .unwrap();
    let dogs = Dog::query().count(db).await.unwrap();
    let cats = Cat::query().count(db).await.unwrap();
    let all = Animal::query().count(db).await.unwrap();
    json!({"join_dogs": with_dogs, "join_cats": with_cats, "join_animals": with_animals,
           "dogs": dogs, "cats": cats, "animals": all})
}

/// S07 the polymorphic owner preloaded as its subclass, and a subclass reading the base's toys.
async fn s07(db: &Db) -> Value {
    let toys = Toy::query()
        .includes(Toy::owner)
        .order(Toy::id)
        .all(db)
        .await
        .unwrap();
    let owners: Vec<Value> = toys
        .iter()
        .map(|t| match t.owner() {
            crate::schema::OwnerRecord::Animal(a) => {
                json!([t.id.into_inner(), a.id.into_inner(), kind_of(a)])
            }
        })
        .collect();
    let rex = Dog::find(Id::new(1), db).await.unwrap();
    let pip = Dog::find(Id::new(2), db).await.unwrap();
    let ids = |rows: Vec<Toy>| rows.iter().map(|t| t.id.into_inner()).collect::<Vec<_>>();
    json!({
        "owners": owners,
        "rex": ids(rex.related(Dog::toys).order(Toy::id).all(db).await.unwrap()),
        "pip": ids(pip.related(Dog::toys).order(Toy::id).all(db).await.unwrap()),
    })
}
