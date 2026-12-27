use crate::*;
use loco_orm::prelude::*;

#[model]
#[belongs_to(item25: Item25)]
#[has_many(children: Item27)]
pub struct Item26 {
    pub id: Id<Item26>,
    pub item25_id: Id<Item25>,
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
