//! Unit XF: a graph that refers to a sibling attachment (`nested_attributes_test.rb`
//! "circular references do not perform unnecessary queries").
#![allow(missing_docs)]
use loco_orm::prelude::*;
use loco_orm::{Member, Owner};

/// `Ship`: `has_many :parts, autosave`, `has_many :treasures`.
#[model(table_name = "ships")]
#[has_many(parts: XfShipPart, foreign_key = ship_id)]
#[has_many(treasures: XfTreasure, foreign_key = ship_id)]
pub struct XfShip {
    pub id: Id<XfShip>,
    #[validate(presence)]
    pub name: Option<String>,
}

#[model(table_name = "ship_parts")]
pub struct XfShipPart {
    pub id: Id<XfShipPart>,
    #[validate(presence)]
    pub name: Option<String>,
    pub ship_id: Option<Id<XfShip>>,
}

/// `Treasure`: `belongs_to :looter, polymorphic: true` (here always a ship part).
#[model(table_name = "treasures")]
pub struct XfTreasure {
    pub id: Id<XfTreasure>,
    #[polymorphic(XfShipPart = "ShipPart")]
    pub looter: XfTreasureLooter,
    pub ship_id: Option<Id<XfShip>>,
}

// ---- habtm destroy rolled back, cycles, an STI polymorphic has_one ------------------------------------

pub const OH_NOES: &str = "Oh noes!";

/// `association(:parrots).destroy` stubbed to `super; raise`.
fn destroyed_then_raise(_: Owner<'_, XfCycPirate>, _: Member<'_, XfParrot>) -> Result<()> {
    Err(Error::Configuration(OH_NOES.to_owned()))
}

/// `Pirate`: `has_one :ship, autosave`, `has_and_belongs_to_many :parrots, autosave` (and the same
/// with a `destroy` that raises).
#[model(table_name = "pirates")]
#[has_one(ship: XfCycShip, foreign_key = pirate_id, autosave)]
#[has_and_belongs_to_many(parrots: XfParrot, join_table = "parrots_pirates", foreign_key = "pirate_id", association_foreign_key = "parrot_id", autosave)]
#[has_and_belongs_to_many(parrots_raising: XfParrot, join_table = "parrots_pirates", foreign_key = "pirate_id", association_foreign_key = "parrot_id", autosave, after_remove = destroyed_then_raise)]
pub struct XfCycPirate {
    pub id: Id<XfCycPirate>,
    #[validate(presence)]
    pub catchphrase: Option<String>,
}

#[model(table_name = "ships")]
#[belongs_to(pirate: XfCycPirate, foreign_key = pirate_id, autosave)]
pub struct XfCycShip {
    pub id: Id<XfCycShip>,
    #[validate(presence)]
    pub name: Option<String>,
    pub pirate_id: Option<Id<XfCycPirate>>,
}

#[model(table_name = "parrots")]
pub struct XfParrot {
    pub id: Id<XfParrot>,
    #[validate(presence)]
    pub name: Option<String>,
}

/// `face.after_save :count_saves`.
pub static XF_FACE_SAVES: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// `Face`: `belongs_to :polymorphic_human, polymorphic: true`; the STI `SuperHuman` stores its
/// base class name.
#[model(table_name = "faces", callbacks)]
pub struct XfFace {
    pub id: Id<XfFace>,
    #[polymorphic(XfHuman = "Human")]
    pub polymorphic_human: Option<XfFacePolymorphicHuman>,
}

impl Callbacks for XfFace {
    #[allow(
        clippy::unused_async_trait_impl,
        reason = "the trait method is async; the impl must keep the signature"
    )]
    async fn after_write<E: Executor>(&self, op: Op, _db: &E) -> Result<()> {
        if op != Op::Delete {
            XF_FACE_SAVES.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        }
        Ok(())
    }
}

/// The `faces` table as plain columns.
#[model(table_name = "faces")]
pub struct XfFaceRow {
    pub id: Id<XfFaceRow>,
    pub polymorphic_human_id: Option<i64>,
    pub polymorphic_human_type: Option<String>,
}

/// The class names of the family.
#[db_enum]
pub enum XfHumanKind {
    #[stored("Human")]
    Human,
    #[stored("SuperHuman")]
    Super,
}

/// `Human`, the base class. Rails' `humans` has no `type` column and `Class.new(Human)` is a
/// subclass without one; a subtype here is declared by its column, which the test adds.
#[model(table_name = "humans", sti(column = type_))]
pub struct XfHuman {
    pub id: Id<XfHuman>,
    #[column(name = "type")]
    pub type_: Option<XfHumanKind>,
    pub name: Option<String>,
}

/// `SuperHuman < Human`: `has_one :polymorphic_face, as: :polymorphic_human`.
#[model(table_name = "humans", sti(column = type_, kinds = [XfHumanKind::Super], within = [XfHuman]))]
#[has_one(polymorphic_face: XfFace, as = polymorphic_human)]
pub struct XfSuperHuman {
    pub id: Id<XfSuperHuman>,
    #[column(name = "type")]
    pub type_: XfHumanKind,
    pub name: Option<String>,
}
