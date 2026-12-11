//! Unit XF: a graph that refers to a sibling attachment (`nested_attributes_test.rb`
//! "circular references do not perform unnecessary queries").
#![allow(missing_docs)]
use loco_orm::prelude::*;

/// `Ship`: `has_many :parts, autosave`, `has_many :treasures`.
#[model(table = "ships")]
#[has_many(parts: XfShipPart, foreign_key = ship_id)]
#[has_many(treasures: XfTreasure, foreign_key = ship_id)]
pub struct XfShip {
    pub id: Id<XfShip>,
    #[validate(presence)]
    pub name: Option<String>,
}

#[model(table = "ship_parts")]
pub struct XfShipPart {
    pub id: Id<XfShipPart>,
    #[validate(presence)]
    pub name: Option<String>,
    pub ship_id: Option<Id<XfShip>>,
}

/// `Treasure`: `belongs_to :looter, polymorphic: true` (here always a ship part).
#[model(table = "treasures")]
pub struct XfTreasure {
    pub id: Id<XfTreasure>,
    #[morph_to(XfShipPart = "ShipPart")]
    pub looter: XfTreasureLooter,
    pub ship_id: Option<Id<XfShip>>,
}
