use crate::*;
use loco_orm::prelude::*;

#[model]
#[belongs_to(item05: Item05)]
#[has_many(children: Item07)]
#[belongs_to(hub: Item00)]
pub struct Item06 {
    pub id: Id<Item06>,
    pub item05_id: Id<Item05>,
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
