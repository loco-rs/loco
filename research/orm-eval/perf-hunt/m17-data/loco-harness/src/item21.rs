use crate::*;
use loco_orm::prelude::*;

#[model]
#[belongs_to(item20: Item20)]
#[has_many(children: Item22)]
#[belongs_to(hub: Item00)]
pub struct Item21 {
    pub id: Id<Item21>,
    pub item20_id: Id<Item20>,
    pub hub_id: Id<Item00>,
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
