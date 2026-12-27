use crate::*;
use loco_orm::prelude::*;

#[model]
#[belongs_to(item13: Item13)]
#[has_many(children: Item15)]
pub struct Item14 {
    pub id: Id<Item14>,
    pub item13_id: Id<Item13>,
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
