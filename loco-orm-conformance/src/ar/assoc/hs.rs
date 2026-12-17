//! Unit CB (D128): `Sink` / `Kitchen` / `Source` of `has_and_belongs_to_many_associations_test.rb`
//! (`test_has_and_belongs_to_many_with_belongs_to`), over the schema's `sinks`, `kitchens`,
//! `humans` and the `edges` join table.
#![allow(missing_docs)]

use loco_orm::prelude::*;

/// `Kitchen`: `has_one :sink`.
#[model(table_name = "kitchens")]
#[has_one(sink: HsSink, foreign_key = kitchen_id)]
pub struct HsKitchen {
    pub id: Id<HsKitchen>,
}
crate::ser_model!(HsKitchen);

/// `Source`: a `Human` row (`self.table_name = "humans"`).
#[model(table_name = "humans")]
pub struct HsSource {
    pub id: Id<HsSource>,
    pub name: Option<String>,
}
crate::ser_model!(HsSource);

/// `Sink`: `belongs_to :kitchen`, `has_and_belongs_to_many :sources, join_table: "edges",
/// foreign_key: "sink_id", association_foreign_key: "source_id"`.
#[model(table_name = "sinks")]
#[belongs_to(kitchen: HsKitchen, foreign_key = kitchen_id)]
#[has_and_belongs_to_many(sources: HsSource, join_table = "edges", foreign_key = "sink_id", association_foreign_key = "source_id")]
pub struct HsSink {
    pub id: Id<HsSink>,
    pub kitchen_id: Option<Id<HsKitchen>>,
}
crate::ser_model!(HsSink);

// ---- D110: `inverse_associations_test.rb:1070`, `Interest` with both `belongs_to :human` and
// `belongs_to :zine`, each inverse named `interests` ------------------------------------------

/// `Human`: `has_many :interests, inverse_of: :human`.
#[model(table_name = "humans")]
#[has_many(interests: HsInterest, foreign_key = human_id, inverse_of = human)]
pub struct HsHuman {
    pub id: Id<HsHuman>,
    pub name: Option<String>,
}
crate::ser_model!(HsHuman);

/// `Zine`: `has_many :interests, inverse_of: :zine`.
#[model(table_name = "zines")]
#[has_many(interests: HsInterest, foreign_key = zine_id, inverse_of = zine)]
pub struct HsZine {
    pub id: Id<HsZine>,
    pub title: Option<String>,
}
crate::ser_model!(HsZine);

/// `Interest`: `belongs_to :human, inverse_of: :interests` and `belongs_to :zine, inverse_of:
/// :interests`. The polymorphic columns are not read by the port.
#[model(table_name = "interests")]
#[belongs_to(human: HsHuman, foreign_key = human_id, inverse_of = interests)]
#[belongs_to(zine: HsZine, foreign_key = zine_id, inverse_of = interests)]
pub struct HsInterest {
    pub id: Id<HsInterest>,
    pub topic: Option<String>,
    pub human_id: Option<Id<HsHuman>>,
    pub zine_id: Option<Id<HsZine>>,
}
crate::ser_model!(HsInterest);

// ---- D401: `autosave_association_test.rb:1842`, a `Chef` that belongs to either designer ----------

/// `CakeDesigner`: `has_one :chef, as: :employable`.
#[model(table_name = "cake_designers")]
#[has_one(chef: HsChef, as = employable)]
pub struct HsCakeDesigner {
    pub id: Id<HsCakeDesigner>,
}
crate::ser_model!(HsCakeDesigner);

/// `DrinkDesigner`: `has_one :chef, as: :employable`.
#[model(table_name = "drink_designers")]
#[has_one(chef: HsChef, as = employable)]
pub struct HsDrinkDesigner {
    pub id: Id<HsDrinkDesigner>,
    pub name: Option<String>,
}
crate::ser_model!(HsDrinkDesigner);

/// `Chef`: `belongs_to :employable, polymorphic: true`, closed over both designers.
#[model(table_name = "chefs")]
pub struct HsChef {
    pub id: Id<HsChef>,
    pub department_id: Option<i32>,
    #[polymorphic(HsCakeDesigner, HsDrinkDesigner)]
    pub employable: Option<HsChefEmployable>,
    #[timestamp(created)]
    pub created_at: NaiveDateTime,
    #[timestamp(updated)]
    pub updated_at: NaiveDateTime,
}
crate::ser_model!(HsChef);
