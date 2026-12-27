// A relation named like a model verb (`Post::becomes`) would shadow it (Rails: "You tried to
// define an association named becomes .. conflict with a method already defined").

use loco_orm::prelude::*;

#[model(table_name = "sa_authors")]
#[has_many(becomes: Thing)]
pub struct Author {
    pub id: Id<Author>,
}

#[model(table_name = "sa_things")]
pub struct Thing {
    pub id: Id<Thing>,
}

fn main() {}
