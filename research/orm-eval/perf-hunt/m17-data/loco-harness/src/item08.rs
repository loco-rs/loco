use crate::*;
use loco_orm::prelude::*;

#[model]
#[belongs_to(item07: Item07)]
#[has_many(children: Item09)]
pub struct Item08 {
    pub id: Id<Item08>,
    pub item07_id: Id<Item07>,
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
