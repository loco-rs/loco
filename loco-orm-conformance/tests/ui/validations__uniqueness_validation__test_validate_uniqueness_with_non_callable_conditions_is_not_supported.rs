// Rails: `validates_uniqueness_of :title, conditions: Topic.where(approved: true)` raises
// ArgumentError (not callable). `unique(conditions = ..)` takes a function, so a relation is
// rejected by the compiler.
use loco_orm::prelude::*;
use loco_orm_conformance::ar::*;

#[model(table = "topics")]
pub struct Topic {
    pub id: Id<Topic>,
    #[validate(unique(conditions = Topic::approved))]
    pub title: Option<String>,
    pub approved: Option<bool>,
}

fn main() {}
