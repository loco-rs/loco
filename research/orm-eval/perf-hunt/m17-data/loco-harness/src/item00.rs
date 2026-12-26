use crate::*;
use loco_orm::prelude::*;

#[model]
#[has_many(children: Item01)]
#[has_many(spokes3: Item03, foreign_key = hub_id)]
#[has_many(spokes6: Item06, foreign_key = hub_id)]
#[has_many(spokes9: Item09, foreign_key = hub_id)]
#[has_many(spokes12: Item12, foreign_key = hub_id)]
#[has_many(spokes15: Item15, foreign_key = hub_id)]
#[has_many(spokes18: Item18, foreign_key = hub_id)]
#[has_many(spokes21: Item21, foreign_key = hub_id)]
#[has_many(spokes24: Item24, foreign_key = hub_id)]
#[has_many(spokes27: Item27, foreign_key = hub_id)]
pub struct Item00 {
    pub id: Id<Item00>,
    pub name: String,
    pub slug: String,
    pub body: Option<String>,
    #[column(default)]
    pub hits: i32,
    pub active: bool,
    pub score: f64,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}
