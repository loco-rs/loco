use crate::*;
use loco_orm::prelude::*;

#[model]
#[belongs_to(item18: Item18)]
#[has_many(children: Item20)]
pub struct Item19 {
    pub id: Id<Item19>,
    pub item18_id: Id<Item18>,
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
