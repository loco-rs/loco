//! `autosave_association_test.rb` rows ruled `na(R09)` that have an observable after all (D3622).
//!
//! Rails stubs `save` on one child to run `super` and then raise "Oh noes!". The same failure here is
//! a child whose `after_write` callback fails when its name is "Oh noes!": the write of the child has
//! happened, then the error propagates, and every change of the graph must be taken back.
use crate::habtm::each_habtm_class;
use loco_orm::error::ErrorKind;
use loco_orm::prelude::*;
use loco_orm::{Graph, Relation};
use loco_orm_conformance::oracle::{check_held, check_passes};
use loco_orm_conformance::prelude::*;
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};

const OH_NOES: &str = "Oh noes!";
/// `save` is `super; destroy; raise`: the row writes, deletes itself, then fails.
const DESTROY_OH_NOES: &str = "Oh noes! (destroys itself)";

/// `assert_raise(RuntimeError)`: the failure is the stubbed one, not another.
fn is_oh_noes<T>(outcome: &Result<T>) -> bool {
    matches!(outcome, Err(Error::Configuration(m)) if m == OH_NOES)
}

fn oh_noes() -> Error {
    Error::Configuration(OH_NOES.to_owned())
}

/// `Pirate` with `has_one :ship` and `has_many :birds`, both `autosave`.
#[model(table_name = "pirates", callbacks)]
#[has_one(ship: XqShip, foreign_key = pirate_id, autosave)]
#[has_many(birds: XqBird, foreign_key = pirate_id, autosave)]
pub struct XqPirate {
    pub id: Id<XqPirate>,
    #[validate(presence)]
    pub catchphrase: Option<String>,
}

impl Callbacks for XqPirate {
    fn before_create(_new: &mut Draft<'_, Self>) -> Result<()> {
        PIRATE_SAVES.fetch_add(1, SeqCst);
        Ok(())
    }

    /// Runs for a save that has nothing to write, too.
    fn before_update(_changes: &mut Draft<'_, Self>) -> Result<()> {
        PIRATE_SAVES.fetch_add(1, SeqCst);
        Ok(())
    }

    async fn after_write_in<E: Primary + loco_orm::Lockable>(&self, _op: Op, db: &E) -> Result<()> {
        if self.catchphrase.as_deref() == Some(DESTROY_OH_NOES) {
            loco_orm::raw::execute(&format!("DELETE FROM pirates WHERE id = {}", self.id))
                .run()
                .on(db)
                .await?;
            return Err(oh_noes());
        }
        Ok(())
    }

    #[allow(
        clippy::unused_async_trait_impl,
        reason = "the Callbacks trait fixes the async signature; test code"
    )]
    async fn after_write<E: Executor>(&self, _op: Op, _db: &E) -> Result<()> {
        if matches!(self.catchphrase.as_deref(), Some(OH_NOES)) {
            return Err(oh_noes());
        }
        Ok(())
    }
}

/// `Ship`: `belongs_to :pirate` (autosave), `has_many :parts` (autosave); saving a ship called "Oh noes!" fails.
#[model(table_name = "ships", callbacks)]
#[belongs_to(pirate: XqPirate, foreign_key = pirate_id, autosave)]
#[has_many(parts: XqShipPart, foreign_key = ship_id, autosave)]
pub struct XqShip {
    pub id: Id<XqShip>,
    #[validate(presence)]
    pub name: Option<String>,
    pub pirate_id: Option<Id<XqPirate>>,
}

impl Callbacks for XqShip {
    fn before_create(_new: &mut Draft<'_, Self>) -> Result<()> {
        SHIP_SAVES.fetch_add(1, SeqCst);
        Ok(())
    }

    /// Runs for a save that has nothing to write, too.
    fn before_update(_changes: &mut Draft<'_, Self>) -> Result<()> {
        SHIP_SAVES.fetch_add(1, SeqCst);
        Ok(())
    }

    async fn after_write_in<E: Primary + loco_orm::Lockable>(&self, _op: Op, db: &E) -> Result<()> {
        if self.name.as_deref() == Some(DESTROY_OH_NOES) {
            loco_orm::raw::execute(&format!("DELETE FROM ships WHERE id = {}", self.id))
                .run()
                .on(db)
                .await?;
            return Err(oh_noes());
        }
        Ok(())
    }

    #[allow(
        clippy::unused_async_trait_impl,
        reason = "the Callbacks trait fixes the async signature; test code"
    )]
    async fn after_write<E: Executor>(&self, _op: Op, _db: &E) -> Result<()> {
        if matches!(self.name.as_deref(), Some(OH_NOES)) {
            return Err(oh_noes());
        }
        Ok(())
    }
}

#[model(table_name = "ship_parts", callbacks)]
pub struct XqShipPart {
    pub id: Id<XqShipPart>,
    #[validate(presence)]
    pub name: Option<String>,
    pub ship_id: Option<Id<XqShip>>,
}

impl Callbacks for XqShipPart {
    fn before_create(_new: &mut Draft<'_, Self>) -> Result<()> {
        PART_SAVES.fetch_add(1, SeqCst);
        Ok(())
    }

    /// Runs for a save that has nothing to write, too.
    fn before_update(_changes: &mut Draft<'_, Self>) -> Result<()> {
        PART_SAVES.fetch_add(1, SeqCst);
        Ok(())
    }
}

/// `Bird`: saving a bird called "Oh noes!" fails.
#[model(table_name = "birds", callbacks)]
pub struct XqBird {
    pub id: Id<XqBird>,
    #[validate(presence)]
    pub name: Option<String>,
    pub pirate_id: Option<Id<XqPirate>>,
}

impl Callbacks for XqBird {
    #[allow(
        clippy::unused_async_trait_impl,
        reason = "the Callbacks trait fixes the async signature; test code"
    )]
    async fn after_write<E: Executor>(&self, op: Op, _db: &E) -> Result<()> {
        if op == Op::Delete && self.name.as_deref() == Some("birds_1") {
            return Err(oh_noes());
        }
        if op != Op::Delete && self.name.as_deref() == Some(OH_NOES) {
            return Err(oh_noes());
        }
        Ok(())
    }
}

/// `reflect_on_association(name).options[:autosave]`.
const fn autosave<R: Relation>(_relation: R) -> Option<bool> {
    R::AUTOSAVE
}

/// Rails counts the runs of `save_*_association`; here each save of the associated record counts,
/// one that has nothing to write included.
static PIRATE_SAVES: AtomicUsize = AtomicUsize::new(0);
static SHIP_SAVES: AtomicUsize = AtomicUsize::new(0);
static PART_SAVES: AtomicUsize = AtomicUsize::new(0);

/// `ship.parts.build(name: "part"); ship.save!`: the `parts` association is saved once.
#[tokio::test]
async fn autosave_association__test_autosave_collection_association_callbacks_get_called_once() {
    let cx = Cx::new(&["ships"]).await;
    let tx = cx.tx().await;
    PART_SAVES.store(0, SeqCst);
    Graph::create(XqShip::new().set(XqShip::name, "Nights Dirty Lightning"))
        .has_many(
            XqShip::parts,
            XqShipPart::new().set(XqShipPart::name, "part"),
        )
        .save()
        .on(&tx)
        .await
        .unwrap();
    check("L111", &PART_SAVES.load(SeqCst));
}

/// A bidirectional autosave (`Ship.pirate` and `Pirate.ship`, both `autosave`): `pirate.build_ship; pirate.save!`
/// saves the ship once, not once from each side.
#[tokio::test]
async fn autosave_association__test_autosave_has_one_association_callbacks_get_called_once() {
    let cx = Cx::new(&["ships"]).await;
    let tx = cx.tx().await;
    check_held("L117", &["assert"], autosave(XqShip::pirate) == Some(true));
    check_held("L118", &["assert"], autosave(XqPirate::ship) == Some(true));
    SHIP_SAVES.store(0, SeqCst);
    Graph::create(XqPirate::new().set(XqPirate::catchphrase, "Aye"))
        .has_one(
            XqPirate::ship,
            XqShip::new().set(XqShip::name, "Nights Dirty Lightning"),
        )
        .save()
        .on(&tx)
        .await
        .unwrap();
    check("L131", &SHIP_SAVES.load(SeqCst));
}

/// `ship.build_pirate(catchphrase: "Aye"); ship.save!`: the pirate is saved once.
#[tokio::test]
async fn autosave_association__test_autosave_belongs_to_association_callbacks_get_called_once() {
    let cx = Cx::new(&["ships"]).await;
    let tx = cx.tx().await;
    PIRATE_SAVES.store(0, SeqCst);
    Graph::create(XqShip::new().set(XqShip::name, "Nights Dirty Lightning"))
        .belongs_to(
            XqShip::pirate,
            XqPirate::new().set(XqPirate::catchphrase, "Aye"),
        )
        .save()
        .on(&tx)
        .await
        .unwrap();
    check("L146", &PIRATE_SAVES.load(SeqCst));
}

const CATCH: &str = "Don' botharrr talkin' like one, savvy?";
const SHIP: &str = "Nights Dirty Lightning";

/// `@pirate = Pirate.create(catchphrase: ..); @ship = @pirate.create_ship(name: ..)`.
async fn pirate_with_ship(tx: &Transaction<'_>) -> (XqPirate, XqShip) {
    let pirate = XqPirate::new()
        .set(XqPirate::catchphrase, CATCH)
        .create()
        .on(tx)
        .await
        .unwrap();
    let ship = XqShip::new()
        .set(XqShip::name, SHIP)
        .set(XqShip::pirate_id, pirate.id)
        .create()
        .on(tx)
        .await
        .unwrap();
    (pirate, ship)
}

/// `@pirate.catchphrase = "Arr"; @pirate.ship.name = "The Vile Serpent"` then the ship's save raises: the pirate
/// and the ship are as they were.
#[tokio::test]
async fn autosave_association__test_should_rollback_any_changes_if_an_exception_occurred_while_saving(
) {
    let cx = Cx::new(&["ships"]).await;
    let tx = cx.tx().await;
    let (pirate, ship) = pirate_with_ship(&tx).await;
    let before = (pirate.catchphrase.clone(), ship.name.clone());
    // The stubbed ship's `save` is `super` then `raise`: here the ship's name is the failing one.
    let outcome = Graph::update(pirate.clone().change().set(XqPirate::catchphrase, "Arr"))
        .has_one(
            XqPirate::ship,
            Graph::update(ship.clone().change().set(XqShip::name, OH_NOES)),
        )
        .save()
        .on(&tx)
        .await;
    check_held("L1792#0", &["assert_raises"], is_oh_noes(&outcome));
    check_err("L1792#0", &outcome.map(|_| ()));
    let after = (
        XqPirate::find(pirate.id).on(&tx).await.unwrap().catchphrase,
        XqShip::find(ship.id).on(&tx).await.unwrap().name,
    );
    check("L1793", &(after == before).then_some(after));
}

/// `@ship.pirate.catchphrase = "Arr"; @ship.name = ..` then the pirate's save raises (the pirate is saved first,
/// then the ship): the ship and the pirate are as they were.
#[tokio::test]
async fn autosave_association__test_should_rollback_any_changes_if_an_exception_occurred_while_saving_2(
) {
    let cx = Cx::new(&["ships"]).await;
    let tx = cx.tx().await;
    let (pirate, ship) = pirate_with_ship(&tx).await;
    let before = (pirate.catchphrase.clone(), ship.name.clone());
    let outcome = Graph::update(ship.clone().change().set(XqShip::name, "The Vile Serpent"))
        .belongs_to(
            XqShip::pirate,
            Graph::update(pirate.clone().change().set(XqPirate::catchphrase, OH_NOES)),
        )
        .save()
        .on(&tx)
        .await;
    check_held("L1994#0", &["assert_raises"], is_oh_noes(&outcome));
    check_err("L1994#0", &outcome.map(|_| ()));
    let after = (
        XqPirate::find(pirate.id).on(&tx).await.unwrap().catchphrase,
        XqShip::find(ship.id).on(&tx).await.unwrap().name,
    );
    check("L1995", &(after == before).then_some(after));
}

/// The birds' names as stored.
async fn bird_names(birds: &[XqBird], tx: &Transaction<'_>) -> Vec<Option<String>> {
    let mut out = Vec::new();
    for bird in birds {
        out.push(XqBird::find(bird.id).on(tx).await.unwrap().name);
    }
    out
}

/// `@pirate.catchphrase = "Arr"` and every bird renamed; the first bird's save raises: the pirate and all
/// the birds are as they were.
#[tokio::test]
async fn autosave_association__test_should_rollback_any_changes_if_an_exception_occurred_while_saving_3(
) {
    let cx = Cx::new(&["ships"]).await;
    let tx = cx.tx().await;
    let pirate = XqPirate::new()
        .set(XqPirate::catchphrase, CATCH)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let mut birds = Vec::new();
    for name in ["Posideons Killer", "Killer bandita Dionne"] {
        birds.push(
            XqBird::new()
                .set(XqBird::name, name)
                .set(XqBird::pirate_id, pirate.id)
                .create()
                .on(&tx)
                .await
                .unwrap(),
        );
    }
    let before = (pirate.catchphrase.clone(), bird_names(&birds, &tx).await);
    let graph = Graph::update(pirate.clone().change().set(XqPirate::catchphrase, "Arr"))
        .has_many(
            XqPirate::birds,
            Graph::update(birds[0].clone().change().set(XqBird::name, OH_NOES)),
        )
        .has_many(
            XqPirate::birds,
            Graph::update(
                birds[1]
                    .clone()
                    .change()
                    .set(XqBird::name, "Privateers Greed"),
            ),
        );
    let outcome = graph.save().on(&tx).await;
    check_held("L2152#0", &["assert_raises"], is_oh_noes(&outcome));
    check_err("L2152#0", &outcome.map(|_| ()));
    let after = (
        XqPirate::find(pirate.id).on(&tx).await.unwrap().catchphrase,
        bird_names(&birds, &tx).await,
    );
    let unchanged = after == before;
    let mut names = vec![after.0];
    names.extend(after.1);
    check("L2153", &unchanged.then_some(names));
    // The two habtm classes.
    macro_rules! habtm {
        ($Pirate:ty, $Parrot:ty, $rel:expr) => {{
            let (pirate, parrots) = <$Pirate>::with_parrots(&tx).await;
            let graph = Graph::update(pirate.clone().change().set(<$Pirate>::catchphrase, "Arr"))
                .habtm_loaded(
                    $rel,
                    Graph::update(parrots[0].clone().change().set(<$Parrot>::name, OH_NOES)),
                )
                .habtm_loaded(
                    $rel,
                    Graph::update(
                        parrots[1]
                            .clone()
                            .change()
                            .set(<$Parrot>::name, "Privateers Greed"),
                    ),
                );
            let outcome = graph.save().on(&tx).await;
            check_held("L2152#0", &["assert_raises"], is_oh_noes(&outcome));
            check_err("L2152#0", &outcome.map(|_| ()));
            let (catchphrase, stored) = pirate.stored(&tx).await;
            let mut names = vec![catchphrase];
            names.extend(stored.into_iter().filter_map(|p| p.name));
            check("L2153", &names);
        }};
    }
    each_habtm_class!(habtm);
}

/// `ShipWithoutNestedAttributes`: `has_many :prisoners, inverse_of: :ship`; `validates :name, presence: true`
/// (declared twice in Rails).
#[model(table_name = "ships")]
#[has_many(prisoners: XqPrisoner, foreign_key = ship_id)]
pub struct XqCyclicShip {
    pub id: Id<XqCyclicShip>,
    #[validate(presence)]
    pub name: Option<String>,
}

/// `Prisoner`: `belongs_to :ship, autosave: true, inverse_of: :prisoners`.
#[model(table_name = "prisoners")]
#[belongs_to(ship: XqCyclicShip, foreign_key = ship_id, autosave)]
pub struct XqPrisoner {
    pub id: Id<XqPrisoner>,
    pub ship_id: Option<Id<XqCyclicShip>>,
}

/// `ship.prisoners.build`: the prisoner's autosaved `belongs_to :ship` points back at the ship, and the cycle
/// does not validate the ship twice: one error on `name`.
#[tokio::test]
async fn autosave_association__test_cyclic_autosaves_do_not_add_multiple_validations() {
    let _cx = Cx::new(&[]).await;
    let graph =
        Graph::create(XqCyclicShip::new()).has_many(XqCyclicShip::prisoners, XqPrisoner::new());
    let errors = graph.validate();
    check_held("L169", &["refute_predicate"], errors.is_err());
    check(
        "L170",
        &errors.err().map_or(0, |e| e.on(XqCyclicShip::name).count()),
    );
}

/// `@pirate.ship`'s save is `super; destroy; raise`, and the pirate was changed: the destruction goes back with the rest.
#[tokio::test]
async fn autosave_association__test_should_rollback_destructions_if_an_exception_occurred_while_saving_a_child(
) {
    let cx = Cx::new(&["ships"]).await;
    let tx = cx.tx().await;
    let (pirate, ship) = pirate_with_ship(&tx).await;
    let outcome = Graph::update(
        pirate
            .clone()
            .change()
            .set(XqPirate::catchphrase, "Changed Catchphrase"),
    )
    .has_one(
        XqPirate::ship,
        Graph::update(ship.clone().change().set(XqShip::name, DESTROY_OH_NOES)),
    )
    .save()
    .on(&tx)
    .await;
    check_held("L1258#0", &["assert_raises"], is_oh_noes(&outcome));
    check_err("L1258#0", &outcome.map(|_| ()));
    let found = XqShip::query()
        .filter(XqShip::id.eq(ship.id))
        .first()
        .on(&tx)
        .await
        .unwrap();
    check_held("L1259", &["refute_nil"], found.is_some());
}

/// `@ship.pirate`'s save is `super; destroy; raise`: the pirate is still there after the ship's save failed.
#[tokio::test]
async fn autosave_association__test_should_rollback_destructions_if_an_exception_occurred_while_saving_a_parent(
) {
    let cx = Cx::new(&["ships"]).await;
    let tx = cx.tx().await;
    let (pirate, ship) = pirate_with_ship(&tx).await;
    let outcome = Graph::update(ship.clone().change().set(XqShip::name, "Renamed"))
        .belongs_to(
            XqShip::pirate,
            Graph::update(
                pirate
                    .clone()
                    .change()
                    .set(XqPirate::catchphrase, DESTROY_OH_NOES),
            ),
        )
        .save()
        .on(&tx)
        .await;
    check_held("L1332#0", &["assert_raises"], is_oh_noes(&outcome));
    check_err("L1332#0", &outcome.map(|_| ()));
    let found = XqPirate::query()
        .filter(XqPirate::id.eq(pirate.id))
        .first()
        .on(&tx)
        .await
        .unwrap();
    check_held("L1333", &["refute_nil"], found.is_some());
}

/// Both birds marked for destruction, the last one's `destroy` is `super; raise`: both birds are still there.
#[tokio::test]
async fn autosave_association__test_should_rollback_destructions_if_an_exception_occurred_while_saving_has_many(
) {
    let cx = Cx::new(&["ships"]).await;
    let tx = cx.tx().await;
    let pirate = XqPirate::new()
        .set(XqPirate::catchphrase, CATCH)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let mut birds = Vec::new();
    for name in ["birds_0", "birds_1"] {
        birds.push(
            XqBird::new()
                .set(XqBird::name, name)
                .set(XqBird::pirate_id, pirate.id)
                .create()
                .on(&tx)
                .await
                .unwrap(),
        );
    }
    let outcome = Graph::of(&pirate)
        .has_many(XqPirate::birds, Destroy(birds[0].clone()))
        .has_many(XqPirate::birds, Destroy(birds[1].clone()))
        .save()
        .on(&tx)
        .await;
    check_held("L1419", &["assert_raises"], is_oh_noes(&outcome));
    let left = loco_orm_conformance::ar::assoc::a2::Bird::query()
        .filter(
            loco_orm_conformance::ar::assoc::a2::Bird::pirate_id.eq(Id::<
                loco_orm_conformance::ar::assoc::a2::Pirate,
            >::new(
                *pirate.id.get()
            )),
        )
        .order(loco_orm_conformance::ar::assoc::a2::Bird::id)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check(
        "L1420",
        &loco_orm_conformance::ar::assoc::q3::Relation("Bird", left),
    );
}
