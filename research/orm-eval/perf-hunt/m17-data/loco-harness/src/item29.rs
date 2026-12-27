use crate::*;
use loco_orm::prelude::*;

#[model]
#[belongs_to(item28: Item28)]
pub struct Item29 {
    pub id: Id<Item29>,
    pub item28_id: Id<Item28>,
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
