use crate::*;
use loco_orm::prelude::*;

#[model]
#[belongs_to(item01: Item01)]
#[has_many(children: Item03)]
pub struct Item02 {
    pub id: Id<Item02>,
    pub item01_id: Id<Item01>,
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
