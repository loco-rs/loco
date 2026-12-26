use crate::*;
use loco_orm::prelude::*;

#[model]
#[belongs_to(item06: Item06)]
#[has_many(children: Item08)]
pub struct Item07 {
    pub id: Id<Item07>,
    pub item06_id: Id<Item06>,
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
