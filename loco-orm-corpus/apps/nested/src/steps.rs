//! Workload steps. Each returns the JSON `value` the SPEC defines.

use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::AtomicBool;

use loco_orm::prelude::*;
use loco_orm::Graph;
use serde_json::{json, Value};

use crate::schema::{
    Amulet, AmuletParams, Bin, Bird, BirdParams, Captain, CaptainParams, Charm, CharmParams, Dock,
    Lock, Part, PartParams, Peg, Shed, Ship, ShipParams, Tag, Toy, ToyParams, Yard,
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
    "N01" => n01, "N02" => n02, "N03" => n03, "N04" => n04, "N05" => n05, "N06" => n06,
    "N07" => n07, "N08" => n08, "N09" => n09, "N10" => n10, "N11" => n11, "N12" => n12,
    "N13" => n13, "N14" => n14, "N15" => n15, "N16" => n16, "N17" => n17, "N18" => n18, "N19" => n19, "N20" => n20, "N21" => n21, "N22" => n22, "N23" => n23, "N24" => n24, "N25" => n25, "N26" => n26,
}

async fn birds(_db: &Db, captain: Id<Captain>) -> Value {
    let rows = Bird::filter(Bird::captain_id.eq(captain))
        .order(Bird::id)
        .all()
        .await
        .unwrap();
    json!(rows
        .iter()
        .map(|b| json!([b.name, b.color]))
        .collect::<Vec<_>>())
}

fn label(e: &Error) -> String {
    match e {
        Error::TooManyRecords { .. } => "too_many_records".to_owned(),
        Error::NestedNotFound { .. } => "not_found".to_owned(),
        other => other.label().to_string(),
    }
}

fn errors(e: &Error) -> Value {
    match e {
        Error::Validation(v) => json!(v.iter().map(|(a, m)| json!([a, m])).collect::<Vec<_>>()),
        other => json!(label(other)),
    }
}

fn bird(name: &str, color: &str) -> BirdParams {
    BirdParams::new().name(name).color(color)
}

async fn captain(_db: &Db, name: &str) -> Captain {
    Captain::new()
        .set(Captain::name, name)
        .create()
        .await
        .unwrap()
}

/// N01 `Captain.create!(birds_attributes: [..])`: the nested records are created with the owner.
async fn n01(db: &Db) -> Value {
    let made = Graph::create(Captain::new().set(Captain::name, "Hook"))
        .nested(
            Captain::birds,
            vec![bird("Polly", "green"), bird("Kea", "gray")],
        )
        .save()
        .on(db)
        .await
        .unwrap();
    json!({"birds": birds(db, made.id).await})
}

/// N02 an update: one bird renamed by `id`, one destroyed with `_destroy` (`allow_destroy`), one new.
async fn n02(db: &Db) -> Value {
    let c = Captain::filter(Captain::name.eq("Hook"))
        .first()
        .await
        .unwrap()
        .unwrap();
    let all = Bird::filter(Bird::captain_id.eq(c.id))
        .order(Bird::id)
        .all()
        .await
        .unwrap();
    let params = vec![
        BirdParams::new().id(all[0].id).name("Polly II"),
        BirdParams::new().id(all[1].id).destroy(),
        bird("Zed", "blue"),
    ];
    Graph::of(&c)
        .nested(Captain::birds, params)
        .save()
        .on(db)
        .await
        .unwrap();
    json!({"birds": birds(db, c.id).await})
}

/// N03 `reject_if: :all_blank`: a blank record is skipped, the next one is saved.
async fn n03(db: &Db) -> Value {
    let c = Captain::filter(Captain::name.eq("Hook"))
        .first()
        .await
        .unwrap()
        .unwrap();
    let params = vec![bird("", ""), bird("Kiwi", "brown")];
    Graph::of(&c)
        .nested(Captain::birds, params)
        .save()
        .on(db)
        .await
        .unwrap();
    json!({"birds": birds(db, c.id).await})
}

/// N04 `limit: 3`: four records are refused before anything is written.
async fn n04(db: &Db) -> Value {
    let c = Captain::filter(Captain::name.eq("Hook"))
        .first()
        .await
        .unwrap()
        .unwrap();
    let before = Bird::query().count().await.unwrap();
    let params = (0..4)
        .map(|n| bird(&format!("lim{n}"), "red"))
        .collect::<Vec<_>>();
    let r = Graph::of(&c)
        .nested(Captain::birds, params)
        .save()
        .on(db)
        .await;
    json!({"error": r.err().map(|e| label(&e)), "added": Bird::query().count().await.unwrap() - before})
}

/// N05 an `id` the owner does not have: not found, nothing written.
async fn n05(db: &Db) -> Value {
    let c = Captain::filter(Captain::name.eq("Hook"))
        .first()
        .await
        .unwrap()
        .unwrap();
    let other = captain(db, "Other").await;
    let theirs = Bird::new()
        .set(Bird::name, "Theirs")
        .set(Bird::color, "red")
        .set(Bird::captain_id, other.id)
        .create()
        .await
        .unwrap();
    let r = Graph::of(&c)
        .nested(
            Captain::birds,
            vec![BirdParams::new().id(theirs.id).name("Stolen")],
        )
        .save()
        .on(db)
        .await;
    let name = Bird::find(theirs.id).await.unwrap().name;
    json!({"error": r.err().map(|e| label(&e)), "name": name})
}

/// N06 a nested record that fails validation: errors on the owner with the record's position
/// (`index_errors`), nothing saved.
async fn n06(db: &Db) -> Value {
    let before = Bird::query().count().await.unwrap();
    let r = Graph::create(Captain::new().set(Captain::name, "Bad"))
        .nested(Captain::birds, vec![bird("ok", "red"), bird("", "red")])
        .save()
        .on(db)
        .await;
    json!({"errors": r.err().map(|e| errors(&e)),
           "added": Bird::query().count().await.unwrap() - before,
           "captain": Captain::filter(Captain::name.eq("Bad")).exists().await.unwrap()})
}

/// N07 the same without `index_errors` (`toys`): the attribute is `toys.name`.
async fn n07(db: &Db) -> Value {
    let r = Graph::create(Captain::new().set(Captain::name, "BadToys"))
        .nested(
            Captain::toys,
            vec![ToyParams::new().name("fine"), ToyParams::new().name("")],
        )
        .save()
        .on(db)
        .await;
    json!({"errors": r.err().map(|e| errors(&e))})
}

/// N08 `has_one` with `update_only: true`: the current ship is updated whatever `id` says.
async fn n08(db: &Db) -> Value {
    let c = captain(db, "Skipper").await;
    Graph::of(&c)
        .nested(Captain::ship, ShipParams::new().name("Revenge"))
        .save()
        .on(db)
        .await
        .unwrap();
    let first = Ship::filter(Ship::captain_id.eq(c.id))
        .first()
        .await
        .unwrap()
        .unwrap();
    Graph::of(&c)
        .nested(
            Captain::ship,
            ShipParams::new().id(Id::new(9999)).name("Renamed"),
        )
        .save()
        .on(db)
        .await
        .unwrap();
    let ships = Ship::filter(Ship::captain_id.eq(c.id))
        .order(Ship::id)
        .all()
        .await
        .unwrap();
    json!({"count": ships.len(), "name": ships[0].name, "same_row": ships[0].id == first.id})
}

/// N09 `reject_if` proc: a toy named "skip" is not saved.
async fn n09(db: &Db) -> Value {
    let c = captain(db, "Toyman").await;
    Graph::of(&c)
        .nested(
            Captain::toys,
            vec![ToyParams::new().name("skip"), ToyParams::new().name("keep")],
        )
        .save()
        .on(db)
        .await
        .unwrap();
    let toys = Toy::filter(Toy::captain_id.eq(c.id)).all().await.unwrap();
    json!(toys.iter().map(|t| t.name.clone()).collect::<Vec<_>>())
}

/// N10 `_destroy` without `allow_destroy` (`toys`) is ignored: a new toy is created, an existing one
/// kept and updated.
async fn n10(db: &Db) -> Value {
    let c = Captain::filter(Captain::name.eq("Toyman"))
        .first()
        .await
        .unwrap()
        .unwrap();
    let keep = Toy::filter(Toy::captain_id.eq(c.id))
        .first()
        .await
        .unwrap()
        .unwrap();
    Graph::of(&c)
        .nested(
            Captain::toys,
            vec![
                ToyParams::new().id(keep.id).name("kept").destroy(),
                ToyParams::new().name("new").destroy(),
            ],
        )
        .save()
        .on(db)
        .await
        .unwrap();
    let toys = Toy::filter(Toy::captain_id.eq(c.id))
        .order(Toy::id)
        .all()
        .await
        .unwrap();
    json!(toys.iter().map(|t| t.name.clone()).collect::<Vec<_>>())
}

async fn counts(_db: &Db) -> Value {
    json!({"sheds": Shed::query().count().await.unwrap(), "bins": Bin::query().count().await.unwrap(),
           "tags": Tag::query().count().await.unwrap(),
           "tags_orphaned": Tag::filter(Tag::yard_id.is_null()).count().await.unwrap()})
}

async fn yard(_db: &Db, name: &str) -> Yard {
    Yard::filter(Yard::name.eq(name))
        .first()
        .await
        .unwrap()
        .unwrap()
}

/// N11 destroy an owner: `dependent: :destroy` sheds go, `:delete_all` bins go, `:nullify` tags stay
/// with no owner.
async fn n11(db: &Db) -> Value {
    let before = counts(db).await;
    yard(db, "plain").await.destroy().await.unwrap();
    json!({"before": before, "after": counts(db).await,
           "yard": Yard::filter(Yard::name.eq("plain")).exists().await.unwrap()})
}

/// N12 `dependent: :restrict_with_error`: `destroy` is false, a base error names the relation, the
/// owner stays.
async fn n12(db: &Db) -> Value {
    let y = yard(db, "locked").await;
    let ok = y.try_destroy().await.unwrap();
    let why = match y.destroy().await {
        Err(Error::Validation(v)) => v
            .iter()
            .map(|(a, m)| format!("{a}: {m}"))
            .collect::<Vec<_>>(),
        _ => vec![],
    };
    json!({"destroyed": ok, "errors": why, "yard": Yard::filter(Yard::name.eq("locked")).exists().await.unwrap(),
           "locks": Lock::query().count().await.unwrap()})
}

/// N13 `dependent: :restrict_with_exception`: raises `DeleteRestrictionError`, the owner stays.
async fn n13(db: &Db) -> Value {
    let r = yard(db, "docked").await.destroy().await;
    let (refused, message) = match &r {
        Err(e @ Error::DeleteRestricted { .. }) => (true, e.to_string()),
        _ => (false, String::new()),
    };
    json!({"refused": refused, "message": message,
           "yard": Yard::filter(Yard::name.eq("docked")).exists().await.unwrap(),
           "docks": Dock::query().count().await.unwrap()})
}

/// N14 an owner whose restricted relations are empty is destroyed.
async fn n14(db: &Db) -> Value {
    let r = yard(db, "empty").await.destroy().await;
    json!({"destroyed": r.is_ok(), "yard": Yard::filter(Yard::name.eq("empty")).exists().await.unwrap()})
}

/// N15 take the restricting children away, then the owner goes.
async fn n15(db: &Db) -> Value {
    Lock::filter(Lock::id.gt(Id::new(0)))
        .delete_all()
        .await
        .unwrap();
    let r = yard(db, "locked").await.destroy().await;
    json!({"destroyed": r.is_ok()})
}

/// N16 `belongs_to` with nested attributes: `Ship.create!(captain_attributes: {..})` creates the owner.
async fn n16(db: &Db) -> Value {
    let ship = Graph::create(Ship::new().set(Ship::name, "Adrift"))
        .nested(Ship::captain, CaptainParams::new().name("Auto"))
        .save()
        .on(db)
        .await
        .unwrap();
    let c = Captain::find(ship.captain_id.unwrap()).await.unwrap();
    json!({"captain": c.name})
}

/// N17 exactly `limit` records are allowed.
async fn n17(db: &Db) -> Value {
    let c = captain(db, "Limit").await;
    let params = (0..3)
        .map(|n| bird(&format!("ok{n}"), "red"))
        .collect::<Vec<_>>();
    let r = Graph::of(&c)
        .nested(Captain::birds, params)
        .save()
        .on(db)
        .await;
    json!({"error": r.err().map(|e| label(&e)), "birds": birds(db, c.id).await})
}

/// N18 `_destroy` as a form sends it: "0" and "false" keep the record, "1" and "true" destroy it.
async fn n18(db: &Db) -> Value {
    let c = Captain::filter(Captain::name.eq("Limit"))
        .first()
        .await
        .unwrap()
        .unwrap();
    let all = Bird::filter(Bird::captain_id.eq(c.id))
        .order(Bird::id)
        .all()
        .await
        .unwrap();
    let params: Vec<BirdParams> = serde_json::from_value(json!([
        {"id": all[0].id.get(), "_destroy": "0", "name": "kept0"},
        {"id": all[1].id.get(), "_destroy": "false", "name": "kept1"},
        {"id": all[2].id.get(), "_destroy": "true"},
    ]))
    .unwrap();
    Graph::of(&c)
        .nested(Captain::birds, params)
        .save()
        .on(db)
        .await
        .unwrap();
    json!({"birds": birds(db, c.id).await})
}

async fn parts(_db: &Db, captain: Id<Captain>) -> Value {
    let owned = Bird::filter(Bird::captain_id.eq(captain))
        .order(Bird::id)
        .all()
        .await
        .unwrap();
    let mut out = Vec::new();
    for b in owned {
        let ps = Part::filter(Part::bird_id.eq(b.id))
            .order(Part::id)
            .all()
            .await
            .unwrap();
        out.push(json!([
            b.name,
            ps.iter().map(|p| p.name.clone()).collect::<Vec<_>>()
        ]));
    }
    json!(out)
}

fn part(name: &str) -> PartParams {
    PartParams::new().name(name)
}

/// N19 attributes of nested attributes: `birds_attributes: [{ parts_attributes: [..] }]`, one transaction.
async fn n19(db: &Db) -> Value {
    let made = Graph::create(Captain::new().set(Captain::name, "Deep"))
        .nested(
            Captain::birds,
            vec![
                bird("Rio", "blue").parts_attributes(vec![part("wing"), part("beak")]),
                bird("Zazu", "red").parts_attributes(vec![part("tail")]),
            ],
        )
        .save()
        .on(db)
        .await
        .unwrap();
    json!({"tree": parts(db, made.id).await})
}

/// N20 update at both levels: a grandchild renamed by `id`, one destroyed (`_destroy`), one added.
async fn n20(db: &Db) -> Value {
    let c = Captain::filter(Captain::name.eq("Deep"))
        .first()
        .await
        .unwrap()
        .unwrap();
    let rio = Bird::filter(Bird::name.eq("Rio"))
        .first()
        .await
        .unwrap()
        .unwrap();
    let ps = Part::filter(Part::bird_id.eq(rio.id))
        .order(Part::id)
        .all()
        .await
        .unwrap();
    let params = vec![BirdParams::new().id(rio.id).parts_attributes(vec![
        PartParams::new().id(ps[0].id).name("wing II"),
        PartParams::new().id(ps[1].id).destroy(),
        part("claw"),
    ])];
    Graph::of(&c)
        .nested(Captain::birds, params)
        .save()
        .on(db)
        .await
        .unwrap();
    json!({"tree": parts(db, c.id).await})
}

/// N21 a grandchild that fails validation: filed on the owner with both positions, and nothing is
/// written, the new owner and bird included.
async fn n21(db: &Db) -> Value {
    let before = (
        Captain::query().count().await.unwrap(),
        Bird::query().count().await.unwrap(),
        Part::query().count().await.unwrap(),
    );
    let r = Graph::create(Captain::new().set(Captain::name, "DeepBad"))
        .nested(
            Captain::birds,
            vec![bird("Ok", "red").parts_attributes(vec![part("fine"), part("")])],
        )
        .save()
        .on(db)
        .await;
    let after = (
        Captain::query().count().await.unwrap(),
        Bird::query().count().await.unwrap(),
        Part::query().count().await.unwrap(),
    );
    json!({"errors": r.err().map(|e| errors(&e)), "unchanged": before == after})
}

/// N22 `limit: :charm_limit`, a method on the owner: a captain named "Tight.." takes one charm.
async fn n22(db: &Db) -> Value {
    let tight = captain(db, "Tight").await;
    let roomy = captain(db, "Roomy").await;
    let two = || vec![CharmParams::new().name("a"), CharmParams::new().name("b")];
    let a = Graph::of(&tight)
        .nested(Captain::charms, two())
        .save()
        .on(db)
        .await;
    let b = Graph::of(&roomy)
        .nested(Captain::charms, two())
        .save()
        .on(db)
        .await;
    json!({"tight": a.err().map(|e| label(&e)), "roomy": b.err().map(|e| label(&e)),
           "charms": Charm::query().count().await.unwrap()})
}

/// N23 `reject_if: :reject_charm`, a method on the owner: a charm named like the owner is skipped.
async fn n23(db: &Db) -> Value {
    let roomy = Captain::filter(Captain::name.eq("Roomy"))
        .first()
        .await
        .unwrap()
        .unwrap();
    Graph::of(&roomy)
        .nested(
            Captain::charms,
            vec![
                CharmParams::new().name("Roomy"),
                CharmParams::new().name("lucky"),
            ],
        )
        .save()
        .on(db)
        .await
        .unwrap();
    let names = Charm::filter(Charm::captain_id.eq(roomy.id))
        .order(Charm::id)
        .all()
        .await
        .unwrap();
    json!(names.iter().map(|c| c.name.clone()).collect::<Vec<_>>())
}

/// N24 `limit: -> { 2 }`, a proc: three amulets are refused, two are saved.
async fn n24(db: &Db) -> Value {
    let c = captain(db, "Amulets").await;
    let three: Vec<AmuletParams> = (0..3)
        .map(|n| AmuletParams::new().name(format!("m{n}")))
        .collect();
    let a = Graph::of(&c)
        .nested(Captain::amulets, three)
        .save()
        .on(db)
        .await;
    let two: Vec<AmuletParams> = (0..2)
        .map(|n| AmuletParams::new().name(format!("k{n}")))
        .collect();
    let b = Graph::of(&c)
        .nested(Captain::amulets, two)
        .save()
        .on(db)
        .await;
    json!({"three": a.err().map(|e| label(&e)), "two": b.err().map(|e| label(&e)),
           "amulets": Amulet::query().count().await.unwrap()})
}

/// N25 `dependent: :destroy_async` (Rails with the `:inline` queue): the children are destroyed once the
/// owner's transaction has committed.
async fn n25(_db: &Db) -> Value {
    let y = Yard::new().set(Yard::name, "async").create().await.unwrap();
    Peg::new()
        .set(Peg::name, "a1")
        .set(Peg::yard_id, y.id)
        .create()
        .await
        .unwrap();
    Peg::new()
        .set(Peg::name, "a2")
        .set(Peg::yard_id, y.id)
        .create()
        .await
        .unwrap();
    let before = Peg::filter(Peg::yard_id.eq(y.id)).count().await.unwrap();
    y.clone().destroy().await.unwrap();
    json!({"pegs_before": before, "pegs_after": Peg::filter(Peg::yard_id.eq(y.id)).count().await.unwrap(),
           "yard": Yard::filter(Yard::name.eq("async")).exists().await.unwrap()})
}

/// N26 an owner whose destroy is rolled back enqueues nothing: its children stay.
async fn n26(db: &Db) -> Value {
    let y = Yard::new()
        .set(Yard::name, "rolled")
        .create()
        .await
        .unwrap();
    Peg::new()
        .set(Peg::name, "keep-1")
        .set(Peg::yard_id, y.id)
        .create()
        .await
        .unwrap();
    Peg::new()
        .set(Peg::name, "keep-2")
        .set(Peg::yard_id, y.id)
        .create()
        .await
        .unwrap();
    let r: Result<()> = db
        .transaction(async |_tx| {
            y.clone().destroy().await?;
            Err(Error::Configuration("rollback".into()))
        })
        .await;
    json!({"failed": r.is_err(), "pegs": Peg::filter(Peg::yard_id.eq(y.id)).count().await.unwrap(),
           "yard": Yard::filter(Yard::name.eq("rolled")).exists().await.unwrap()})
}
