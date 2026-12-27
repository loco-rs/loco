use crate::*;
use loco_orm::prelude::*;

#[model]
#[belongs_to(item21: Item21)]
#[has_many(children: Item23)]
pub struct Item22 {
    pub id: Id<Item22>,
    pub item21_id: Id<Item21>,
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
