use crate::*;
use loco_orm::prelude::*;

#[model]
#[belongs_to(item02: Item02)]
#[has_many(children: Item04)]
#[belongs_to(hub: Item00)]
pub struct Item03 {
    pub id: Id<Item03>,
    pub item02_id: Id<Item02>,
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
