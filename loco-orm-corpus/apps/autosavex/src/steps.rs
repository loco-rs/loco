//! Workload steps. Each returns a JSON value (the SPEC defines it).

use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::AtomicBool;

use loco_orm::error::ValidationErrors;
use loco_orm::prelude::*;
use loco_orm::{Destroy, Graph};
use serde_json::{json, Value};

use crate::schema::{Bird, Captain, Ship};

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

/// True when the run is against PostgreSQL (kept for the harness; no step differs).
pub static PG: AtomicBool = AtomicBool::new(false);

macro_rules! steps {
    ($($id:literal => $f:ident),+ $(,)?) => {
        pub const ALL: &[(&str, Step)] = &[$(($id, |db| Box::pin($f(db)))),+];
    };
}

steps! { "A01" => a01, "A02" => a02, "A03" => a03, "A04" => a04, "A05" => a05, "A06" => a06, "A07" => a07, "A08" => a08, "A09" => a09, "A10" => a10 }

fn errs(e: &ValidationErrors) -> Value {
    json!({"ok": false, "details": e.details().map(|(a, k, _)| json!([a, k.code()])).collect::<Vec<_>>(),
           "full": e.full_messages()})
}

fn outcome<T>(r: &Result<T>) -> Value {
    match r {
        Ok(_) => json!({"ok": true}),
        Err(Error::Validation(e)) => errs(e),
        Err(other) => json!({"ok": false, "error": other.label()}),
    }
}

async fn counts(_db: &Db) -> Value {
    json!([
        Captain::query().count().await.unwrap(),
        Ship::query().count().await.unwrap(),
        Bird::query().count().await.unwrap()
    ])
}

async fn hook(_db: &Db) -> Captain {
    Captain::filter(Captain::name.eq("hook"))
        .first()
        .await
        .unwrap()
        .unwrap()
}

async fn bird(_db: &Db, name: &str) -> Bird {
    Bird::filter(Bird::name.eq(name))
        .first()
        .await
        .unwrap()
        .unwrap()
}

async fn birds(_db: &Db) -> Vec<String> {
    Bird::query()
        .order(Bird::id)
        .all()
        .await
        .unwrap()
        .into_iter()
        .map(|b| b.name.unwrap_or_default())
        .collect()
}

/// A01 a new parent with a has_one and a has_many (autosave): all saved, the children carry the parent's key.
async fn a01(db: &Db) -> Value {
    let r = Graph::create(Captain::new().set(Captain::name, "Smee"))
        .has_one(Captain::ship, Ship::new().set(Ship::name, "Revenge"))
        .has_many(
            Captain::birds,
            Bird::new().set(Bird::name, "Sam").set(Bird::color, "red"),
        )
        .save()
        .on(db)
        .await;
    let c = r.as_ref().ok().map(|c| *c.id.get());
    let ship_owner = Ship::filter(Ship::name.eq("Revenge"))
        .first()
        .await
        .unwrap()
        .and_then(|s| s.captain_id.map(|i| *i.get()));
    let bird_owner = bird(db, "Sam").await.captain_id.map(|i| *i.get());
    json!({"result": outcome(&r), "same_owner": [c == ship_owner, c == bird_owner], "counts": counts(db).await})
}

/// A02 an invalid child of a new parent (autosave): nothing is saved; the error is `birds.name` / `ship.name`.
async fn a02(db: &Db) -> Value {
    let r = Graph::create(Captain::new().set(Captain::name, "Bad"))
        .has_one(Captain::ship, Ship::new().set(Ship::name, ""))
        .has_many(
            Captain::birds,
            Bird::new().set(Bird::name, "").set(Bird::color, "red"),
        )
        .save()
        .on(db)
        .await;
    json!({"result": outcome(&r), "counts": counts(db).await})
}

/// A03 `index_errors`: the position of the invalid one in the key.
async fn a03(db: &Db) -> Value {
    let r = Graph::create(Captain::new().set(Captain::name, "Idx"))
        .has_many(
            Captain::indexed_birds,
            Bird::new().set(Bird::name, "ok").set(Bird::color, "red"),
        )
        .has_many(
            Captain::indexed_birds,
            Bird::new().set(Bird::name, "").set(Bird::color, "red"),
        )
        .index_errors()
        .save()
        .on(db)
        .await;
    json!({"result": outcome(&r), "counts": counts(db).await})
}

/// A04 a stored parent, a changed stored child (autosave): the child is saved with the parent.
async fn a04(db: &Db) -> Value {
    let c = hook(db).await;
    let polly = bird(db, "polly").await;
    let r = Graph::of(&c)
        .has_many(
            Captain::birds,
            Graph::update(polly.change().set(Bird::name, "polly 2")),
        )
        .save()
        .on(db)
        .await;
    json!({"result": outcome(&r), "birds": birds(db).await})
}

/// A05 `has_many` without autosave: a changed stored child is not saved, a new one is.
async fn a05(db: &Db) -> Value {
    let c = hook(db).await;
    let kiwi = bird(db, "kiwi").await;
    let r = Graph::of(&c)
        .has_many(
            Captain::plain_birds,
            Graph::update(kiwi.change().set(Bird::name, "kiwi 2")),
        )
        .has_many(
            Captain::plain_birds,
            Bird::new()
                .set(Bird::name, "newbie")
                .set(Bird::color, "blue"),
        )
        .save()
        .on(db)
        .await;
    json!({"result": outcome(&r), "birds": birds(db).await})
}

/// A06 `mark_for_destruction` with autosave: the child is destroyed with the parent's save.
async fn a06(db: &Db) -> Value {
    let c = hook(db).await;
    let newbie = bird(db, "newbie").await;
    let r = Graph::of(&c)
        .has_many(Captain::birds, Destroy(newbie))
        .save()
        .on(db)
        .await;
    json!({"result": outcome(&r), "birds": birds(db).await})
}

/// A07 `autosave: false`: an attached ship is not written.
async fn a07(db: &Db) -> Value {
    let r = Graph::create(Captain::new().set(Captain::name, "Flint"))
        .has_one(Captain::manual_ship, Ship::new().set(Ship::name, "Walrus"))
        .save()
        .on(db)
        .await;
    json!({"result": outcome(&r), "counts": counts(db).await})
}

/// A08 `validate: false`: an invalid child is not checked and is written (the columns allow NULL).
async fn a08(db: &Db) -> Value {
    let r = Graph::create(Captain::new().set(Captain::name, "Lax"))
        .has_many(
            Captain::unchecked_birds,
            Bird::new().set(Bird::name, "").set(Bird::color, "red"),
        )
        .save()
        .on(db)
        .await;
    json!({"result": outcome(&r), "counts": counts(db).await})
}

/// A09 a `belongs_to` with autosave: the new parent is saved first and its key lands on the child.
async fn a09(db: &Db) -> Value {
    let r = Graph::create(Ship::new().set(Ship::name, "Pearl"))
        .belongs_to(Ship::captain, Captain::new().set(Captain::name, "Jack"))
        .save()
        .on(db)
        .await;
    let linked = match &r {
        Ok(s) => Captain::find(s.captain_id.unwrap()).await.unwrap().name,
        Err(_) => None,
    };
    json!({"result": outcome(&r), "captain": linked, "counts": counts(db).await})
}

/// A10 a changed stored child that is invalid (autosave): the parent's save fails with the child's error.
async fn a10(db: &Db) -> Value {
    let c = hook(db).await;
    let kiwi = bird(db, "kiwi").await;
    let r = Graph::of(&c)
        .has_many(
            Captain::birds,
            Graph::update(kiwi.change().set(Bird::name, "")),
        )
        .save()
        .on(db)
        .await;
    json!({"result": outcome(&r), "birds": birds(db).await})
}
