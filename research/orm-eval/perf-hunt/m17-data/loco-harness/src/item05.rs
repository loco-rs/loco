use crate::*;
use loco_orm::prelude::*;

#[model]
#[belongs_to(item04: Item04)]
#[has_many(children: Item06)]
pub struct Item05 {
    pub id: Id<Item05>,
    pub item04_id: Id<Item04>,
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
