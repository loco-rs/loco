use crate::*;
use loco_orm::prelude::*;

#[model]
#[belongs_to(item09: Item09)]
#[has_many(children: Item11)]
pub struct Item10 {
    pub id: Id<Item10>,
    pub item09_id: Id<Item09>,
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
