//! Workload steps. Each returns `{"state": ..}` (the tables afterwards) and what the step asks about.

use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::AtomicBool;

use loco_orm::prelude::*;
use loco_orm::Graph;
use serde_json::{json, Value};

use crate::schema::{
    Bird, BirdParams, Boat, BoatParams, Captain, Ship, ShipParams, Toy, ToyParams,
};

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

/// True when the run is against PostgreSQL (kept for the harness; no step differs).
pub static PG: AtomicBool = AtomicBool::new(false);

macro_rules! steps {
    ($($id:literal => $f:ident),+ $(,)?) => {
        pub const ALL: &[(&str, Step)] = &[$(($id, |db| Box::pin($f(db)))),+];
    };
}

steps! {
    "Y01" => y01, "Y02" => y02, "Y03" => y03, "Y04" => y04,
    "Y05" => y05, "Y06" => y06, "Y07" => y07, "Y08" => y08,
}

async fn state(_db: &Db) -> Value {
    let captains = Captain::query().order(Captain::id).all().await.unwrap();
    let birds = Bird::query().order(Bird::id).all().await.unwrap();
    let toys = Toy::query().order(Toy::id).all().await.unwrap();
    let boats = Boat::query().order(Boat::id).all().await.unwrap();
    let ships = Ship::query().order(Ship::id).all().await.unwrap();
    json!({
        "captains": captains.iter().map(|c| c.name.clone()).collect::<Vec<_>>(),
        "birds": birds.iter().map(|b| json!([b.name, b.color, b.captain_id.map(|i| *i.get())])).collect::<Vec<_>>(),
        "toys": toys.iter().map(|t| json!([t.name, t.captain_id.map(|i| *i.get())])).collect::<Vec<_>>(),
        "boats": boats.iter().map(|b| json!([b.name, b.captain_id.map(|i| *i.get())])).collect::<Vec<_>>(),
        "ships": ships.iter().map(|s| json!([s.name, s.captain_id.map(|i| *i.get())])).collect::<Vec<_>>(),
    })
}

async fn hook(_db: &Db) -> Captain {
    Captain::filter(Captain::name.eq("Hook"))
        .first()
        .await
        .unwrap()
        .unwrap()
}

fn bird(name: &str, color: &str) -> BirdParams {
    BirdParams::new().name(name).color(color)
}

fn errors(e: &Error) -> Value {
    match e {
        Error::Validation(v) => json!(v.iter().map(|(a, m)| json!([a, m])).collect::<Vec<_>>()),
        other => json!(other.label()),
    }
}

/// Y01 a `has_one` without `update_only`: a new boat replaces the current one, whose key is set NULL.
async fn y01(db: &Db) -> Value {
    let c = hook(db).await;
    Graph::of(&c)
        .nested(Captain::boat, BoatParams::new().name("Galleon"))
        .save()
        .on(db)
        .await
        .unwrap();
    json!({"state": state(db).await})
}

/// Y02 `allow_destroy` on a `has_one`: `_destroy` removes the boat, and the ship (`update_only`) too.
async fn y02(db: &Db) -> Value {
    let c = hook(db).await;
    let boat = Boat::filter(Boat::captain_id.eq(c.id))
        .first()
        .await
        .unwrap()
        .unwrap();
    Graph::of(&c)
        .nested(Captain::boat, BoatParams::new().id(boat.id).destroy())
        .save()
        .on(db)
        .await
        .unwrap();
    Graph::of(&c)
        .nested(Captain::ship, ShipParams::new().destroy())
        .save()
        .on(db)
        .await
        .unwrap();
    json!({"state": state(db).await})
}

/// Y03 `_destroy` with `reject_if`: a new record flagged `_destroy` is not built, an existing one is destroyed,
/// `:all_blank` ignores the `_destroy` key.
async fn y03(db: &Db) -> Value {
    let c = hook(db).await;
    let polly = Bird::filter(Bird::name.eq("Polly"))
        .first()
        .await
        .unwrap()
        .unwrap();
    Graph::of(&c)
        .nested(
            Captain::birds,
            vec![
                bird("Ghost", "grey").destroy(),
                BirdParams::new().id(polly.id).destroy(),
                bird("", ""),
            ],
        )
        .save()
        .on(db)
        .await
        .unwrap();
    Graph::of(&c)
        .nested(
            Captain::toys,
            vec![
                ToyParams::new().name("skip").destroy(),
                ToyParams::new().name("ball"),
            ],
        )
        .save()
        .on(db)
        .await
        .unwrap();
    json!({"state": state(db).await})
}

/// Y04 `index_errors` with several invalid records: `birds[0].name` and `birds[2].name`.
async fn y04(db: &Db) -> Value {
    let c = hook(db).await;
    let r = Graph::of(&c)
        .nested(
            Captain::birds,
            vec![bird("", "x"), bird("Fine", "y"), bird("", "z")],
        )
        .save()
        .on(db)
        .await;
    json!({"ok": r.is_ok(), "errors": r.err().map(|e| errors(&e)), "state": state(db).await})
}

fn label(e: &Error) -> &'static str {
    match e {
        Error::TooManyRecords { .. } => "too_many_records",
        _ => "other",
    }
}

/// Y05 `limit` counts the attributes sent (a `_destroy` one too), not the rows stored.
async fn y05(db: &Db) -> Value {
    let c = hook(db).await;
    let three = Graph::of(&c)
        .nested(
            Captain::birds,
            vec![bird("A", "1"), bird("B", "2"), bird("C", "3").destroy()],
        )
        .save()
        .on(db)
        .await;
    let four = Graph::of(&c)
        .nested(Captain::birds, vec![bird("D", "4"); 4])
        .save()
        .on(db)
        .await;
    json!({
        "three": three.as_ref().map_or_else(|e| label(e), |_| "ok"),
        "four": four.as_ref().map_or_else(|e| label(e), |_| "ok"),
        "state": state(db).await,
    })
}

/// Y06 `update_only` with no ship yet creates one.
async fn y06(db: &Db) -> Value {
    let c = Captain::new()
        .set(Captain::name, "Smee")
        .create()
        .await
        .unwrap();
    Graph::of(&c)
        .nested(Captain::ship, ShipParams::new().name("Skiff"))
        .save()
        .on(db)
        .await
        .unwrap();
    let ships = Ship::filter(Ship::captain_id.eq(c.id))
        .count()
        .await
        .unwrap();
    json!({"ships": ships, "state": state(db).await})
}

/// Y07 an owner and its nested records saved in a transaction that fails halfway (a unique violation on the second toy).
async fn y07(db: &Db) -> Value {
    let r = db
        .transaction(async |tx| {
            Graph::create(Captain::new().set(Captain::name, "Nibs"))
                .nested(
                    Captain::toys,
                    vec![ToyParams::new().name("kite"), ToyParams::new().name("kite")],
                )
                .save()
                .on(tx)
                .await?;
            Ok::<_, Error>(())
        })
        .await;
    json!({"error": r.err().map(|_| "unique"), "state": state(db).await})
}

/// Y08 the nested save succeeds, then the outer transaction rolls back: the owner and the rows go.
async fn y08(db: &Db) -> Value {
    let tx = db.begin().await.unwrap();
    Graph::create(Captain::new().set(Captain::name, "Tootles"))
        .nested(Captain::toys, vec![ToyParams::new().name("drum")])
        .save()
        .on(&tx)
        .await
        .unwrap();
    tx.rollback().await.unwrap();
    let n = Captain::filter(Captain::name.eq("Tootles"))
        .count()
        .await
        .unwrap();
    json!({"rolled_back": n, "state": state(db).await})
}
