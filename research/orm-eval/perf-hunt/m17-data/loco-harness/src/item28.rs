use crate::*;
use loco_orm::prelude::*;

#[model]
#[belongs_to(item27: Item27)]
#[has_many(children: Item29)]
pub struct Item28 {
    pub id: Id<Item28>,
    pub item27_id: Id<Item27>,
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
