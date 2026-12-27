// has_one_associations_test.rb: `has_one :errors` / `:save` raises `ArgumentError` ("Association .. should not be allowed"). A relation named `create` expands to `pub const create` next to the model verb of the same name.

use loco_orm::prelude::*;

#[model(table_name = "authors")]
#[has_one(create: Thing)]
pub struct Author {
    pub id: Id<Author>,
}

#[model(table_name = "things")]
pub struct Thing {
    pub id: Id<Thing>,
    pub author_id: Option<Id<Author>>,
}

fn main() {}
