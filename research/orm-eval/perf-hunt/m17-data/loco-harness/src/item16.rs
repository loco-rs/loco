use crate::*;
use loco_orm::prelude::*;

#[model]
#[belongs_to(item15: Item15)]
#[has_many(children: Item17)]
pub struct Item16 {
    pub id: Id<Item16>,
    pub item15_id: Id<Item15>,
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
