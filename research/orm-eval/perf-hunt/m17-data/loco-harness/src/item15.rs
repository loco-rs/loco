use crate::*;
use loco_orm::prelude::*;

#[model]
#[belongs_to(item14: Item14)]
#[has_many(children: Item16)]
#[belongs_to(hub: Item00)]
pub struct Item15 {
    pub id: Id<Item15>,
    pub item14_id: Id<Item14>,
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
