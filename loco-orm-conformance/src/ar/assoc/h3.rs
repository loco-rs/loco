//! Unit H3 (D166): the `WithAnnotationsTest` models (`SpacePirate` of `models/pirate.rb`) and the
//! string-keyed `Speedometer` / `Minivan` pair of `has_many_associations_test.rb`
//! (`speedometer.minivans`). Each annotated relation is its plain twin plus `annotate`.
#![allow(missing_docs)]

use loco_orm::prelude::*;

/// `SpacePirate` (`pirates`): every association has an `_with_annotation` twin whose scope is
/// `annotate("..")`.
#[model(table_name = "pirates")]
#[belongs_to(parrot: HParrot, foreign_key = parrot_id)]
#[belongs_to(parrot_with_annotation: HParrot, foreign_key = parrot_id, scope = |q| q.annotate("that tells jokes"))]
#[has_and_belongs_to_many(parrots: HParrot, join_table = "parrots_pirates", foreign_key = "pirate_id", association_foreign_key = "parrot_id")]
#[has_and_belongs_to_many(parrots_with_annotation: HParrot, join_table = "parrots_pirates", foreign_key = "pirate_id", association_foreign_key = "parrot_id", scope = |q| q.annotate("that are very colorful"))]
#[has_one(ship: HShip, foreign_key = pirate_id)]
#[has_one(ship_with_annotation: HShip, foreign_key = pirate_id, scope = |q| q.annotate("that is a rocket"))]
#[has_many(birds: HBird, foreign_key = pirate_id)]
#[has_many(birds_with_annotation: HBird, foreign_key = pirate_id, scope = |q| q.annotate("that are also parrots"))]
#[has_many(treasures: HTreasure, as = looter)]
#[has_many(treasure_estimates: HPriceEstimate, through = treasures, source = price_estimates)]
#[has_many(treasure_estimates_with_annotation: HPriceEstimate, through = treasures, source = price_estimates, scope = |q| q.annotate("yarrr"))]
pub struct SpacePirate {
    pub id: Id<SpacePirate>,
    pub catchphrase: Option<String>,
    pub parrot_id: Option<Id<HParrot>>,
    pub non_validated_parrot_id: Option<Id<HParrot>>,
    pub created_on: Option<NaiveDateTime>,
    pub updated_on: Option<NaiveDateTime>,
}
crate::ser_model!(SpacePirate);

#[model(table_name = "parrots")]
pub struct HParrot {
    pub id: Id<HParrot>,
    pub name: Option<String>,
    #[column(default)]
    pub breed: Option<i32>,
    pub color: Option<String>,
    pub parrot_sti_class: Option<String>,
    pub killer_id: Option<i32>,
    #[column(default)]
    pub updated_count: Option<i32>,
    #[column(default)]
    pub integer: Option<i32>,
    #[timestamp(none)]
    pub created_at: Option<NaiveDateTime>,
    pub created_on: Option<NaiveDateTime>,
    #[timestamp(none)]
    pub updated_at: Option<NaiveDateTime>,
    pub updated_on: Option<NaiveDateTime>,
}
crate::ser_model!(HParrot);

#[model(table_name = "ships")]
pub struct HShip {
    pub id: Id<HShip>,
    pub name: Option<String>,
    pub pirate_id: Option<Id<SpacePirate>>,
    pub developer_id: Option<i64>,
    pub update_only_pirate_id: Option<i32>,
    #[column(default)]
    pub treasures_count: Option<i32>,
    #[timestamp(none)]
    pub created_at: Option<NaiveDateTime>,
    pub created_on: Option<NaiveDateTime>,
    #[timestamp(none)]
    pub updated_at: Option<NaiveDateTime>,
    pub updated_on: Option<NaiveDateTime>,
}
crate::ser_model!(HShip);

#[model(table_name = "birds")]
pub struct HBird {
    pub id: Id<HBird>,
    pub name: Option<String>,
    pub color: Option<String>,
    pub pirate_id: Option<Id<SpacePirate>>,
}
crate::ser_model!(HBird);

#[model(table_name = "treasures")]
#[has_many(price_estimates: HPriceEstimate, as = estimate_of)]
pub struct HTreasure {
    pub id: Id<HTreasure>,
    pub name: Option<String>,
    #[column(name = "type")]
    pub type_: Option<String>,
    #[polymorphic(SpacePirate)]
    pub looter: HLooter,
    pub ship_id: Option<i64>,
}
crate::ser_model!(HTreasure);

#[model(table_name = "price_estimates")]
pub struct HPriceEstimate {
    pub id: Id<HPriceEstimate>,
    #[polymorphic(HTreasure = "Treasure")]
    pub estimate_of: HEstimateOf,
    pub price: Option<i32>,
    pub currency: Option<String>,
}
crate::ser_model!(HPriceEstimate);

/// `Speedometer` (`speedometer.rb`): keyed on `speedometer_id`, `has_many :minivans`.
#[model(table_name = "speedometers")]
#[has_many(minivans: HMinivan, foreign_key = speedometer_id)]
pub struct HSpeedometer {
    #[primary_key]
    pub speedometer_id: String,
    pub name: Option<String>,
    pub dashboard_id: Option<String>,
}
crate::ser_model!(HSpeedometer);

/// `Minivan` (`minivans`): no primary key (`id: false`, `minivan_id` is an ordinary column).
#[model(table_name = "minivans", primary_key = none)]
pub struct HMinivan {
    pub minivan_id: Option<String>,
    pub name: Option<String>,
    pub speedometer_id: Option<String>,
    pub color: Option<String>,
}
crate::ser_model!(HMinivan);
