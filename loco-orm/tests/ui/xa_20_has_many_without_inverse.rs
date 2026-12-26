// Rails `has_many :posts` where the target has no `belongs_to`.
use loco_orm::prelude::*;

#[model]
#[has_many(posts: Item)]
pub struct Owner {
    pub id: Id<Owner>,
}

#[model]
pub struct Item {
    pub id: Id<Item>,
}

fn main() {}
