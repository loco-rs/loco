// The accessor of a loaded relation is an inherent method, so `author.destroy()` would be the rows
// and not the verb: such a name is refused.

use loco_orm::prelude::*;

#[model(table_name = "sa_authors")]
#[has_many(destroy: Post)]
pub struct Author {
    pub id: Id<Author>,
}

#[model(table_name = "sa_posts")]
#[belongs_to(valid: Author, foreign_key = author_id)]
pub struct Post {
    pub id: Id<Post>,
    pub author_id: Id<Author>,
}

#[model(table_name = "sa_sponsors")]
pub struct Sponsor {
    pub id: Id<Sponsor>,
    #[polymorphic(Author, Post)]
    pub readonly: Morph,
}

fn main() {}
