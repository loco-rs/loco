use crate::*;
use loco_orm::prelude::*;

#[model]
#[belongs_to(item16: Item16)]
#[has_many(children: Item18)]
pub struct Item17 {
    pub id: Id<Item17>,
    pub item16_id: Id<Item16>,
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
