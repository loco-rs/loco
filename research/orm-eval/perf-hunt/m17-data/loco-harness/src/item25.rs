use crate::*;
use loco_orm::prelude::*;

#[model]
#[belongs_to(item24: Item24)]
#[has_many(children: Item26)]
pub struct Item25 {
    pub id: Id<Item25>,
    pub item24_id: Id<Item24>,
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
