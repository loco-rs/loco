use crate::*;
use loco_orm::prelude::*;

#[model]
#[belongs_to(item03: Item03)]
#[has_many(children: Item05)]
pub struct Item04 {
    pub id: Id<Item04>,
    pub item03_id: Id<Item03>,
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
