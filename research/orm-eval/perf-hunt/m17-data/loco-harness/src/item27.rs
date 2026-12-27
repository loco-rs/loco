use crate::*;
use loco_orm::prelude::*;

#[model]
#[belongs_to(item26: Item26)]
#[has_many(children: Item28)]
#[belongs_to(hub: Item00)]
pub struct Item27 {
    pub id: Id<Item27>,
    pub item26_id: Id<Item26>,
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
