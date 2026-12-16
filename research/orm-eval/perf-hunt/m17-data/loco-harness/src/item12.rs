use crate::*;
use loco_orm::prelude::*;

#[model]
#[belongs_to(item11: Item11)]
#[has_many(children: Item13)]
#[belongs_to(hub: Item00)]
pub struct Item12 {
    pub id: Id<Item12>,
    pub item11_id: Id<Item11>,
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
