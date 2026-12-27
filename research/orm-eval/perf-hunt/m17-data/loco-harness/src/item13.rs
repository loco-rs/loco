use crate::*;
use loco_orm::prelude::*;

#[model]
#[belongs_to(item12: Item12)]
#[has_many(children: Item14)]
pub struct Item13 {
    pub id: Id<Item13>,
    pub item12_id: Id<Item12>,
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
