// A relation named like a model verb (`Post::becomes`) would shadow it (Rails: "You tried to
// define an association named becomes .. conflict with a method already defined").

use loco_orm::prelude::*;

#[model(table = "sa_authors")]
#[has_many(becomes: Thing)]
pub struct Author {
    pub id: Id<Author>,
}

#[model(table = "sa_things")]
pub struct Thing {
    pub id: Id<Thing>,
    pub author_id: Id<Author>,
}

fn main() {}
