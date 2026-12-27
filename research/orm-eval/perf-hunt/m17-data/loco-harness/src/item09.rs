use crate::*;
use loco_orm::prelude::*;

#[model]
#[belongs_to(item08: Item08)]
#[has_many(children: Item10)]
#[belongs_to(hub: Item00)]
pub struct Item09 {
    pub id: Id<Item09>,
    pub item08_id: Id<Item08>,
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
