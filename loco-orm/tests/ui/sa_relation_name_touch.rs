// `touch` is a record verb (`author.touch(db)`); a `belongs_to` of that name is refused.

use loco_orm::prelude::*;

#[model(table = "sa_authors")]
pub struct Author {
    pub id: Id<Author>,
}

#[model(table = "sa_things")]
#[belongs_to(touch: Author, foreign_key = author_id)]
pub struct Thing {
    pub id: Id<Thing>,
    pub author_id: Id<Author>,
}

fn main() {}
