use crate::*;
use loco_orm::prelude::*;

#[model]
#[belongs_to(item00: Item00)]
#[has_many(children: Item02)]
pub struct Item01 {
    pub id: Id<Item01>,
    pub item00_id: Id<Item00>,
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
