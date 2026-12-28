//! What saving a [`Graph`] does with the records attached to it, where Rails assigns or builds them:
//! a new `has_one` takes the old one's place, a stored child joins its owner, a nested entry goes to
//! the record that was built, and the owner's count columns follow.
//!
//! `SQLite` always, PostgreSQL when `ORM_PG_URL` is set.

use std::sync::Mutex;

use loco_orm::prelude::*;
use loco_orm::write::{Member, Owner};
use loco_orm::{raw, Destroy, Destroyed, Graph, Sibling};

use crate::common;

#[model(table_name = "ga_ships")]
#[has_one(captain: Captain, foreign_key = ship_id)]
#[has_one(cook: Cook, foreign_key = ship_id, dependent = delete)]
#[has_one(flag: Flag, foreign_key = ship_id, nested)]
#[has_one(banner: Flag, foreign_key = ship_id, nested(update_only, allow_destroy))]
#[has_many(parts: Part, foreign_key = ship_id, counter_cache = parts_count, nested(allow_destroy))]
#[has_many(loose: Part, foreign_key = ship_id)]
#[has_many(spares: Part, foreign_key = spare_id, counter_cache = spares_count)]
#[has_many(crew: Berth, foreign_key = ship_id, after_add = berth_added, before_add = berth_adding)]
#[has_many(sailors: Sailor, through = crew, source = sailor)]
#[has_many(mates: Sailor, through = crew, source = sailor)]
#[has_and_belongs_to_many(ports: Port, join_table = "ga_calls")]
#[has_and_belongs_to_many(harbours: Port, join_table = "ga_calls")]
pub struct Ship {
    pub id: Id<Ship>,
    pub name: String,
    pub parts_count: Option<i32>,
    #[column(default)]
    pub spares_count: i32,
}

#[model(table_name = "ga_captains")]
#[belongs_to(ship: Ship, foreign_key = ship_id)]
pub struct Captain {
    pub id: Id<Captain>,
    #[validate(presence)]
    pub name: String,
    pub ship_id: Option<Id<Ship>>,
}

#[model(table_name = "ga_cooks")]
#[belongs_to(ship: Ship, foreign_key = ship_id)]
pub struct Cook {
    pub id: Id<Cook>,
    pub ship_id: Option<Id<Ship>>,
}

#[model(table_name = "ga_flags", params)]
#[belongs_to(ship: Ship, foreign_key = ship_id)]
#[has_many(stripes: Stripe, foreign_key = flag_id, nested)]
pub struct Flag {
    pub id: Id<Flag>,
    pub colour: Option<String>,
    pub size: Option<i32>,
    pub ship_id: Option<Id<Ship>>,
}

#[model(table_name = "ga_stripes", params)]
#[belongs_to(flag: Flag, foreign_key = flag_id, nested)]
pub struct Stripe {
    pub id: Id<Stripe>,
    pub width: Option<i32>,
    pub flag_id: Option<Id<Flag>>,
}

#[model(table_name = "ga_parts", params)]
#[belongs_to(ship: Ship, foreign_key = ship_id, counter_cache = parts_count)]
pub struct Part {
    pub id: Id<Part>,
    #[validate(presence)]
    pub name: String,
    pub ship_id: Option<Id<Ship>>,
    pub spare_id: Option<Id<Ship>>,
}

#[model(table_name = "ga_berths")]
#[belongs_to(ship: Ship, foreign_key = ship_id)]
#[belongs_to(sailor: Sailor, foreign_key = sailor_id)]
pub struct Berth {
    pub id: Id<Berth>,
    pub ship_id: Id<Ship>,
    pub sailor_id: Id<Sailor>,
}

#[model(table_name = "ga_sailors")]
pub struct Sailor {
    pub id: Id<Sailor>,
    pub name: String,
}

#[model(table_name = "ga_ports")]
pub struct Port {
    pub id: Id<Port>,
    pub name: String,
}

static BERTHS: Mutex<Vec<(i64, &'static str)>> = Mutex::new(Vec::new());

tokio::task_local! {
    /// The running test, so that two never see each other's callbacks.
    static RUN: i64;
}

fn heard(what: &'static str) {
    if let Ok(run) = RUN.try_with(|run| *run) {
        BERTHS.lock().unwrap().push((run, what));
    }
}

/// Rails' `added.pet.nil?`: the join row a callback hears of names its target.
fn names_a_sailor(berth: Member<'_, Berth>) -> bool {
    match berth {
        Member::New(values) => values.get(Berth::sailor_id).is_some(),
        Member::Stored(_) => true,
    }
}

fn berth_adding(owner: Owner<'_, Ship>, berth: Member<'_, Berth>) -> loco_orm::Result<()> {
    if !names_a_sailor(berth) {
        heard("no sailor");
    }
    heard(if owner.stored().is_some() {
        "adding"
    } else {
        "adding to new"
    });
    Ok(())
}

fn berth_added(owner: Owner<'_, Ship>, berth: Member<'_, Berth>) -> loco_orm::Result<()> {
    if !names_a_sailor(berth) {
        heard("no sailor");
    }
    heard(if owner.stored().is_some() {
        "added"
    } else {
        "added to new"
    });
    Ok(())
}

fn take(run: i64) -> Vec<&'static str> {
    let mut all = BERTHS.lock().unwrap();
    let mine = all
        .iter()
        .filter(|(r, _)| *r == run)
        .map(|(_, w)| *w)
        .collect();
    all.retain(|(r, _)| *r != run);
    mine
}

async fn dbs(name: &str) -> Vec<Db> {
    let mut out = vec![Db::connect("sqlite::memory:").await.unwrap()];
    out.extend(common::pg(name).await);
    for db in &out {
        let id = match db.dialect() {
            loco_orm::Dialect::Postgres => "id BIGSERIAL PRIMARY KEY",
            _ => "id INTEGER PRIMARY KEY AUTOINCREMENT",
        };
        for (table, columns) in [
            (
                "ga_ships",
                "name TEXT NOT NULL, parts_count INTEGER, spares_count INTEGER NOT NULL DEFAULT 0",
            ),
            ("ga_captains", "name TEXT NOT NULL, ship_id BIGINT"),
            ("ga_cooks", "ship_id BIGINT"),
            ("ga_flags", "colour TEXT, size INTEGER, ship_id BIGINT"),
            ("ga_stripes", "width INTEGER, flag_id BIGINT"),
            (
                "ga_parts",
                "name TEXT NOT NULL, ship_id BIGINT, spare_id BIGINT",
            ),
            (
                "ga_berths",
                "ship_id BIGINT NOT NULL, sailor_id BIGINT NOT NULL",
            ),
            ("ga_sailors", "name TEXT NOT NULL"),
            ("ga_ports", "name TEXT NOT NULL"),
        ] {
            raw::execute(&format!("CREATE TABLE {table} ({id}, {columns})"))
                .run()
                .on(db)
                .await
                .unwrap();
        }
        raw::execute("CREATE TABLE ga_calls (ship_id BIGINT NOT NULL, port_id BIGINT NOT NULL)")
            .run()
            .on(db)
            .await
            .unwrap();
    }
    out
}

fn ship(name: &str) -> impl loco_orm::write::PartialRow<Ship> + Send {
    Ship::new().set(Ship::name, name)
}

fn part(name: &str) -> impl loco_orm::write::PartialRow<Part> + Send {
    Part::new().set(Part::name, name)
}

async fn stored(db: &Db, name: &str) -> Ship {
    Ship::new()
        .set(Ship::name, name)
        .create()
        .on(db)
        .await
        .unwrap()
}

fn params<T: serde::de::DeserializeOwned>(json: serde_json::Value) -> T {
    serde_json::from_value(json).unwrap()
}

/// `firm.build_account; firm.save`: the account it had leaves, as `dependent` says.
#[tokio::test]
async fn a_new_has_one_takes_the_place_of_the_old() {
    for db in &dbs("ga_one").await {
        let ship = stored(db, "a").await;
        let old = ship
            .assoc(Ship::captain)
            .create(Captain::new().set(Captain::name, "old"))
            .on(db)
            .await
            .unwrap();
        let cook = ship
            .assoc(Ship::cook)
            .create(Cook::new())
            .on(db)
            .await
            .unwrap();
        Graph::of(&ship)
            .has_one(Ship::captain, Captain::new().set(Captain::name, "new"))
            .has_one(Ship::cook, Cook::new())
            .save()
            .on(db)
            .await
            .unwrap();
        let now = ship.related(Ship::captain).all().on(db).await.unwrap();
        assert_eq!(
            now.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(),
            ["new"]
        );
        assert_eq!(old.reload().on(db).await.unwrap().ship_id, None);
        // `dependent = delete`
        assert!(Cook::find_by(Cook::id.eq(cook.id))
            .on(db)
            .await
            .unwrap()
            .is_none());
        assert_eq!(ship.related(Ship::cook).count().on(db).await.unwrap(), 1);

        // the record attached last is the one
        Graph::create(self::ship("b"))
            .has_one(Ship::captain, Captain::new().set(Captain::name, "first"))
            .has_one(Ship::captain, Captain::new().set(Captain::name, "second"))
            .save()
            .on(db)
            .await
            .unwrap();
        let names = Captain::query()
            .order(Captain::id)
            .pluck(Captain::name)
            .on(db)
            .await
            .unwrap();
        assert_eq!(names, ["old", "new", "second"]);
    }
}

/// `firm.account = account` and `firm.clients << client` on a stored firm save the record, with its
/// other changes; the change of a record the firm has already needs `autosave`.
#[tokio::test]
async fn a_stored_child_joins_a_stored_owner() {
    for db in &dbs("ga_join").await {
        let (a, b) = (stored(db, "a").await, stored(db, "b").await);
        let captain = |ship: &Ship, name: &str| {
            Captain::new()
                .set(Captain::name, name)
                .set(Captain::ship_id, ship.id)
        };
        let of_a = captain(&a, "of a").create().on(db).await.unwrap();
        let of_b = captain(&b, "of b").create().on(db).await.unwrap();
        Graph::of(&b)
            .has_one(
                Ship::captain,
                Graph::update(of_a.clone().change().set(Captain::name, "moved")),
            )
            .save()
            .on(db)
            .await
            .unwrap();
        let of_a = of_a.reload().on(db).await.unwrap();
        assert_eq!((of_a.ship_id, of_a.name.as_str()), (Some(b.id), "moved"));
        assert_eq!(of_b.reload().on(db).await.unwrap().ship_id, None);

        // the same captain again: no change, and its own change is not saved
        Graph::of(&b)
            .has_one(
                Ship::captain,
                Graph::update(of_a.clone().change().set(Captain::name, "ignored")),
            )
            .save()
            .on(db)
            .await
            .unwrap();
        assert_eq!(of_a.reload().on(db).await.unwrap().name, "moved");

        // one that cannot join stops the save, and the captain stays
        let spare = Captain::new()
            .set(Captain::name, "spare")
            .create()
            .on(db)
            .await
            .unwrap();
        let refused = Graph::of(&b)
            .has_one(
                Ship::captain,
                Graph::update(spare.change().set(Captain::name, "")),
            )
            .save()
            .on(db)
            .await;
        assert!(
            matches!(
                refused,
                Err(loco_orm::Error::HasOneNotSaved {
                    existing: false,
                    ..
                })
            ),
            "{refused:?}"
        );
        assert_eq!(of_a.reload().on(db).await.unwrap().ship_id, Some(b.id));

        let bolt = Part::new()
            .set(Part::name, "bolt")
            .create()
            .on(db)
            .await
            .unwrap();
        let b = Graph::of(&b)
            .has_many(Ship::loose, Graph::of(&bolt))
            .save()
            .on(db)
            .await
            .unwrap();
        assert_eq!(bolt.reload().on(db).await.unwrap().ship_id, Some(b.id));
        assert_eq!(b.parts_count, Some(1));
    }
}

/// `target.increment!`: the owner a save answers has the counts the save left in the table.
#[tokio::test]
async fn the_saved_owner_has_the_new_counts() {
    for db in &dbs("ga_counts").await {
        let check = async |ship: &Ship, parts, spares| {
            assert_eq!(
                (ship.parts_count, ship.spares_count),
                (parts, spares),
                "in memory"
            );
            let row = ship.reload().on(db).await.unwrap();
            assert_eq!(
                (row.parts_count, row.spares_count),
                (parts, spares),
                "stored"
            );
        };
        // NULL counts as 0
        let ship = Graph::create(self::ship("a"))
            .has_many(Ship::parts, part("one"))
            .has_many(Ship::loose, part("two"))
            // counted by the relation alone
            .has_many(Ship::spares, part("three"))
            .save()
            .on(db)
            .await
            .unwrap();
        check(&ship, Some(2), 1).await;

        // nested entries: one more, one gone
        let one = ship
            .related(Ship::parts)
            .order(Part::id)
            .first()
            .on(db)
            .await
            .unwrap()
            .unwrap();
        let entries: Vec<PartParams> = params(serde_json::json!([
            { "name": "four" }, { "name": "five" }, { "id": one.id, "_destroy": true }
        ]));
        let ship = Graph::of(&ship)
            .nested(Ship::parts, entries)
            .save()
            .on(db)
            .await
            .unwrap();
        check(&ship, Some(3), 1).await;

        // a collection set from keys
        let four = Part::find_by(Part::name.eq("four"))
            .on(db)
            .await
            .unwrap()
            .unwrap();
        let ship = Graph::of(&ship)
            .set_ids(Ship::parts, [four.id])
            .save()
            .on(db)
            .await
            .unwrap();
        check(&ship, Some(1), 1).await;

        // the parent a graph saved counts the record
        let saved = Graph::create(part("six"))
            .belongs_to(Part::ship, self::ship("b"))
            .save_saved()
            .on(db)
            .await
            .unwrap();
        check(saved.parent(Part::ship).unwrap(), Some(1), 0).await;

        // a stored child that joins through the proxy counts where the relation alone keeps it
        let ship = saved.parent(Part::ship).unwrap().clone();
        let seven = Part::new()
            .set(Part::name, "seven")
            .create()
            .on(db)
            .await
            .unwrap();
        let seven = ship.assoc(Ship::spares).push(&seven).on(db).await.unwrap();
        ship.assoc(Ship::spares).push(&seven).on(db).await.unwrap();
        assert_eq!(ship.reload().on(db).await.unwrap().spares_count, 1);
        ship.assoc(Ship::spares).replace(&[]).on(db).await.unwrap();
        assert_eq!(ship.reload().on(db).await.unwrap().spares_count, 0);
        ship.assoc(Ship::spares)
            .replace(&[seven])
            .on(db)
            .await
            .unwrap();
        assert_eq!(ship.reload().on(db).await.unwrap().spares_count, 1);
    }
}

/// `pirate.build_ship; pirate.ship_attributes = { .. }`: the attributes go to the ship that was built.
#[tokio::test]
async fn a_nested_entry_goes_to_the_record_that_was_built() {
    for db in &dbs("ga_nested").await {
        let red = || Flag::new().set(Flag::colour, "red").set(Flag::size, 1);
        let entry = || -> FlagParams {
            params(serde_json::json!({ "size": 2, "stripes_attributes": [{ "width": 3 }] }))
        };
        let graph = Graph::create(ship("a"))
            .has_one(Ship::flag, red())
            .nested(Ship::flag, entry());
        assert_eq!(graph.targets(Ship::flag).len(), 1);
        let ship = graph.save().on(db).await.unwrap();
        let flags = ship.related(Ship::flag).all().on(db).await.unwrap();
        assert_eq!(flags.len(), 1);
        assert_eq!(
            (flags[0].colour.as_deref(), flags[0].size),
            (Some("red"), Some(2))
        );
        let stripes = Stripe::query().all().on(db).await.unwrap();
        assert_eq!(
            stripes
                .iter()
                .map(|s| (s.width, s.flag_id))
                .collect::<Vec<_>>(),
            [(Some(3), Some(flags[0].id))]
        );

        // on a stored owner the built flag replaces the stored one, `update_only` or not
        let ship = Graph::of(&ship)
            .has_one(Ship::banner, red())
            .nested(
                Ship::banner,
                params::<FlagParams>(serde_json::json!({ "size": 5 })),
            )
            .save()
            .on(db)
            .await
            .unwrap();
        let now = ship.related(Ship::banner).all().on(db).await.unwrap();
        assert_eq!(now.iter().map(|f| f.size).collect::<Vec<_>>(), [Some(5)]);
        assert_eq!(flags[0].reload().on(db).await.unwrap().ship_id, None);

        // an entry that destroys the built one leaves nothing
        let ship = Graph::create(self::ship("b"))
            .has_one(Ship::banner, red())
            .nested(
                Ship::banner,
                params::<FlagParams>(serde_json::json!({ "_destroy": true })),
            )
            .save()
            .on(db)
            .await
            .unwrap();
        assert_eq!(ship.related(Ship::banner).count().on(db).await.unwrap(), 0);
    }
}

/// The entries inside an entry of a `belongs_to` are saved with the parent.
#[tokio::test]
async fn a_nested_parent_saves_its_own_entries() {
    for db in &dbs("ga_parent").await {
        let flag: FlagParams = params(serde_json::json!({
            "colour": "blue", "stripes_attributes": [{ "width": 7 }]
        }));
        let stripe = Graph::create(Stripe::new().set(Stripe::width, 1))
            .nested(Stripe::flag, flag)
            .save()
            .on(db)
            .await
            .unwrap();
        let widths = Stripe::filter(Stripe::flag_id.eq(stripe.flag_id.unwrap()))
            .order(Stripe::width)
            .pluck(Stripe::width)
            .on(db)
            .await
            .unwrap();
        assert_eq!(widths, [Some(1), Some(7)]);
    }
}

/// `owner.relation.to_a` before the save, over nested attributes and assigned keys.
#[tokio::test]
async fn load_target_holds_what_was_assigned() {
    for db in &dbs("ga_target").await {
        let ship = Graph::create(self::ship("a"))
            .has_many(Ship::parts, part("one"))
            .has_many(Ship::parts, part("two"))
            .has_one(Ship::flag, Flag::new().set(Flag::size, 1))
            .save()
            .on(db)
            .await
            .unwrap();
        let ids = ship
            .related(Ship::parts)
            .order(Part::id)
            .ids()
            .on(db)
            .await
            .unwrap();
        let entries: Vec<PartParams> = params(serde_json::json!([
            { "id": ids[0], "name": "uno" }, { "id": ids[1], "_destroy": true }, { "name": "three" }
        ]));
        let graph = Graph::of(&ship).nested(Ship::parts, entries);
        let target = graph.load_target(Ship::parts).on(db).await.unwrap();
        let mut rows: Vec<_> = target
            .stored
            .iter()
            .map(|(p, gone)| (p.id, p.name.as_str(), *gone))
            .collect();
        rows.sort_by_key(|(id, ..)| *id);
        assert_eq!(rows, [(ids[0], "uno", false), (ids[1], "two", true)]);
        assert_eq!(target.built.len(), 1);
        assert_eq!(target.built[0].get(Part::name).as_deref(), Some("three"));

        // `update_only` assigns to the one stored record
        let graph = Graph::of(&ship).nested(
            Ship::banner,
            params::<FlagParams>(serde_json::json!({ "size": 9 })),
        );
        let target = graph.load_target(Ship::banner).on(db).await.unwrap();
        assert_eq!((target.stored.len(), target.built.len()), (1, 0));
        assert_eq!(target.stored[0].0.size, Some(9));

        // `company.contract_ids = [..]` on a new record, and on a stored one
        let graph = Graph::create(self::ship("b")).set_ids(Ship::parts, [ids[1], ids[0]]);
        let target = graph.load_target(Ship::parts).on(db).await.unwrap();
        assert_eq!(
            target.stored.iter().map(|(p, _)| p.id).collect::<Vec<_>>(),
            [ids[1], ids[0]]
        );
        let none = Graph::of(&ship).set_ids(Ship::parts, Vec::<Id<Part>>::new());
        assert!(none
            .load_target(Ship::parts)
            .on(db)
            .await
            .unwrap()
            .is_empty());
        assert!(graph.includes(Ship::parts, &Part::find(ids[0]).on(db).await.unwrap()));
    }
}

/// `project.developer_ids = ..; project.other_developer_ids = ..` on a new project: neither takes the
/// rows of the other out, whatever table they share.
#[tokio::test]
async fn two_sets_of_keys_over_one_table_both_stay() {
    for db in &dbs("ga_ids").await {
        let mut ports = Vec::new();
        let mut sailors = Vec::new();
        let mut parts = Vec::new();
        for name in ["a", "b", "c"] {
            ports.push(
                Port::new()
                    .set(Port::name, name)
                    .create()
                    .on(db)
                    .await
                    .unwrap()
                    .id,
            );
            sailors.push(
                Sailor::new()
                    .set(Sailor::name, name)
                    .create()
                    .on(db)
                    .await
                    .unwrap()
                    .id,
            );
            parts.push(
                Part::new()
                    .set(Part::name, name)
                    .create()
                    .on(db)
                    .await
                    .unwrap()
                    .id,
            );
        }
        let ship = Graph::create(ship("a"))
            .set_ids(Ship::ports, [ports[0]])
            .set_ids(Ship::harbours, [ports[1], ports[2]])
            .set_ids(Ship::sailors, [sailors[0]])
            .set_ids(Ship::mates, [sailors[1]])
            .set_ids(Ship::parts, [parts[0]])
            .set_ids(Ship::loose, [parts[1]])
            .save()
            .on(db)
            .await
            .unwrap();
        assert_eq!(ship.related(Ship::ports).count().on(db).await.unwrap(), 3);
        assert_eq!(ship.related(Ship::sailors).count().on(db).await.unwrap(), 2);
        assert_eq!(ship.related(Ship::parts).count().on(db).await.unwrap(), 2);
        assert_eq!(ship.parts_count, Some(2));
        // the last set of one relation is the one
        let ship = Graph::create(self::ship("b"))
            .set_ids(Ship::ports, [ports[0], ports[1]])
            .set_ids(Ship::ports, [ports[2]])
            .save()
            .on(db)
            .await
            .unwrap();
        assert_eq!(
            ship.related(Ship::ports).ids().on(db).await.unwrap(),
            [ports[2]]
        );
    }
}

/// Rails looks at the mark only under `autosave`; without it the record is validated and saved.
#[tokio::test]
async fn a_mark_for_destruction_needs_autosave() {
    for db in &dbs("ga_mark").await {
        let invalid = Graph::create(ship("a")).has_many(
            Ship::loose,
            Graph::create(Part::new()).mark_for_destruction(),
        );
        assert!(invalid.validate().is_err());
        let ship = Graph::create(self::ship("a"))
            .has_many(
                Ship::loose,
                Graph::create(part("kept")).mark_for_destruction(),
            )
            // `nested` saves its records: the mark counts
            .has_many(
                Ship::parts,
                Graph::create(part("gone")).mark_for_destruction(),
            )
            .save()
            .on(db)
            .await
            .unwrap();
        let names = Part::query().pluck(Part::name).on(db).await.unwrap();
        assert_eq!(names, ["kept"]);
        // a parent, as well
        let part = Graph::create(self::part("two"))
            .belongs_to(
                Part::ship,
                Graph::create(self::ship("b")).mark_for_destruction(),
            )
            .save()
            .on(db)
            .await
            .unwrap();
        assert!(part.ship_id.is_some());
        // a `Destroy` says nothing else: it does nothing here
        let kept = ship
            .related(Ship::loose)
            .first()
            .on(db)
            .await
            .unwrap()
            .unwrap();
        Graph::of(&ship)
            .has_many(Ship::loose, Destroy(kept.clone()))
            .save()
            .on(db)
            .await
            .unwrap();
        assert_eq!(kept.reload().on(db).await.unwrap().ship_id, Some(ship.id));
    }
}

/// Rails skips a `destroyed?` record in every autosave step: a record destroyed before that the owner
/// still holds is not validated, sends nothing, and the owner's own row is left alone.
#[tokio::test]
async fn a_destroyed_record_is_left_alone() {
    for db in &dbs("ga_destroyed").await {
        let ship = stored(db, "a").await;
        let mut gone = ship
            .assoc(Ship::parts)
            .create(part("gone"))
            .on(db)
            .await
            .unwrap();
        gone.clone().destroy().on(db).await.unwrap();
        gone.name = String::new();
        let ship = ship.reload().on(db).await.unwrap();
        let graph = Graph::of(&ship).has_many(Ship::parts, Destroyed(gone.clone()));
        assert_eq!(graph.targets(Ship::parts).len(), 1);
        graph.validate().unwrap();
        let after = graph.save().on(db).await.unwrap();
        assert_eq!(after.parts_count, ship.parts_count);
        assert_eq!(Part::query().count().on(db).await.unwrap(), 0);

        // through a join table: no row is linked or unlinked
        let port = ship
            .assoc(Ship::ports)
            .create(Port::new().set(Port::name, "x"))
            .on(db)
            .await
            .unwrap();
        Graph::of(&ship)
            .habtm(Ship::ports, Destroyed(port.clone()))
            .save()
            .on(db)
            .await
            .unwrap();
        assert_eq!(
            ship.related(Ship::ports).ids().on(db).await.unwrap(),
            [port.id]
        );

        // a parent: the foreign key stays what it was
        let lost = stored(db, "b").await;
        let part = lost
            .assoc(Ship::loose)
            .create(part("kept"))
            .on(db)
            .await
            .unwrap();
        lost.clone().destroy().on(db).await.unwrap();
        let part = Graph::of(&part)
            .belongs_to(Part::ship, Destroyed(lost.clone()))
            .save()
            .on(db)
            .await
            .unwrap();
        assert_eq!(part.ship_id, Some(lost.id));
    }
}

/// `part.ship = invalid; part.ship_id = other.id`: the record that was assigned is stale and dropped.
#[tokio::test]
async fn a_foreign_key_set_after_the_parent_wins() {
    for db in &dbs("ga_repoint").await {
        let (one, two) = (stored(db, "a").await, stored(db, "b").await);
        let graph = Graph::create(part("x"))
            .belongs_to(Part::ship, ship("stale"))
            .set(Part::ship_id, one.id);
        assert!(graph.targets(Part::ship).is_empty());
        let part = graph.save().on(db).await.unwrap();
        assert_eq!(part.ship_id, Some(one.id));
        assert_eq!(Ship::query().count().on(db).await.unwrap(), 2);

        // another column, or the key the record has, leaves it attached
        let graph = Graph::of(&part)
            .belongs_to(Part::ship, Graph::of(&two))
            .set(Part::name, "y")
            .set(Part::ship_id, two.id);
        assert_eq!(graph.targets(Part::ship).len(), 1);
        let part = graph.set(Part::ship_id, None).save().on(db).await.unwrap();
        assert_eq!((part.name.as_str(), part.ship_id), ("y", None));
    }
}

/// Rails builds no record for a new entry with a truthy `_destroy`, so the target does not list it.
/// `update_only` marks the record it is given for.
#[tokio::test]
async fn a_new_entry_to_destroy_is_not_built() {
    let entry = |json| Graph::create(ship("a")).nested(Ship::parts, params::<PartParams>(json));
    let graph = entry(serde_json::json!({ "name": "x", "_destroy": "1" }));
    assert!(graph.targets(Ship::parts).is_empty());
    let graph = entry(serde_json::json!({ "name": "x", "_destroy": "0" }));
    assert_eq!(graph.targets(Ship::parts).len(), 1);
}

/// Rails `ship.parts.last.errors` after a nested assignment: the entry's own failures.
#[test]
fn a_nested_entry_keeps_its_errors() {
    let entries = serde_json::json!([{ "name": "x" }, { "name": "" }]);
    let entries: Vec<PartParams> = serde_json::from_value(entries).unwrap();
    let graph = Graph::create(ship("a")).nested(Ship::parts, entries);
    let errors = graph.validate().unwrap_err();
    assert!(errors.of_child(Ship::parts, 0).is_none());
    let own = errors.of_child(Ship::parts, 1).unwrap();
    assert_eq!(own.on(Part::name).count(), 1);
}

/// An attached stored record answers its key before the save, a new one none.
#[test]
fn an_attached_record_answers_its_key() {
    let stored = Part {
        id: Id::new(7),
        name: "p".to_owned(),
        ship_id: None,
        spare_id: None,
    };
    let graph = Graph::create(ship("a"))
        .has_many(Ship::parts, Graph::of(&stored))
        .has_many(Ship::parts, part("new"));
    let keys: Vec<_> = graph
        .targets(Ship::parts)
        .iter()
        .map(|t| t.key_text())
        .collect();
    assert_eq!(keys, [Some("7".to_owned()), None]);
}

/// `reject_empty` is Rails' `proc(&:empty?)`: a hash that holds `_destroy` alone is not empty.
#[test]
fn an_entry_with_only_destroy_is_not_empty() {
    use loco_orm::write::NestedParams;
    let empty = |json| params::<PartParams>(json).__empty();
    assert!(empty(serde_json::json!({})));
    assert!(!empty(serde_json::json!({ "_destroy": "0" })));
}

/// One record in memory under two relations of an owner: both hold it once it is saved.
#[tokio::test]
async fn a_sibling_under_a_has_many_is_linked() {
    for db in &dbs("ga_sibling").await {
        let same = Sibling::new();
        let ship = Graph::create(ship("a"))
            .has_many(Ship::parts, Graph::create(part("both")).saved_into(&same))
            .has_many(Ship::spares, same.clone())
            .save()
            .on(db)
            .await
            .unwrap();
        let part = Part::query().first().on(db).await.unwrap().unwrap();
        assert_eq!(
            (part.ship_id, part.spare_id),
            (Some(ship.id), Some(ship.id))
        );
        assert_eq!((ship.parts_count, ship.spares_count), (Some(1), 1));
    }
}

/// A `through` builds its join record through the join association, whose callbacks hear of it.
#[tokio::test]
async fn a_through_runs_the_add_callbacks_of_its_join() {
    for (at, db) in dbs("ga_through").await.iter().enumerate() {
        let run = at as i64;
        RUN.scope(run, async {
            let sailor = || Sailor::new().set(Sailor::name, "x");
            let ship = Graph::create(ship("a"))
                .through(Ship::sailors, sailor())
                .save()
                .on(db)
                .await
                .unwrap();
            assert_eq!(take(run), ["adding", "added"]);
            Graph::of(&ship)
                .through(Ship::sailors, sailor())
                .save()
                .on(db)
                .await
                .unwrap();
            assert_eq!(take(run), ["adding", "added"]);
            let one = ship
                .assoc(Ship::sailors)
                .create_with(sailor(), Berth::new())
                .on(db)
                .await
                .unwrap();
            assert_eq!(take(run), ["adding", "added"]);
            let two = sailor().create().on(db).await.unwrap();
            ship.assoc(Ship::sailors)
                .replace(&[one, two])
                .on(db)
                .await
                .unwrap();
            assert_eq!(take(run), ["adding", "added"]);
        })
        .await;
    }
}
