// associations_test.rb:795 `belongs_to "author"` raises `ArgumentError` (the name must be a symbol). The relation name is an identifier, so a string literal is not one.

use loco_orm::prelude::*;

#[model(table = "authors")]
pub struct Author {
    pub id: Id<Author>,
}

#[model(table = "posts")]
#[belongs_to("author": Author)]
pub struct Post {
    pub id: Id<Post>,
    pub author_id: Option<Id<Author>>,
}

fn main() {}
