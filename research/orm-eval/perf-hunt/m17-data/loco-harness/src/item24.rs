use crate::*;
use loco_orm::prelude::*;

#[model]
#[belongs_to(item23: Item23)]
#[has_many(children: Item25)]
#[belongs_to(hub: Item00)]
pub struct Item24 {
    pub id: Id<Item24>,
    pub item23_id: Id<Item23>,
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
