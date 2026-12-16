use crate::*;
use loco_orm::prelude::*;

#[model]
#[belongs_to(item17: Item17)]
#[has_many(children: Item19)]
#[belongs_to(hub: Item00)]
pub struct Item18 {
    pub id: Id<Item18>,
    pub item17_id: Id<Item17>,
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
