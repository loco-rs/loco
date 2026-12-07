// belongs_to_associations_test.rb: `belongs_to :errors` / `:save` raises `ArgumentError` ("Association .. should not be allowed"). A relation named `find` expands to `pub const find` next to the model verb of the same name.

use loco_orm::prelude::*;

#[model(table = "authors")]
pub struct Author {
    pub id: Id<Author>,
}

#[model(table = "things")]
#[belongs_to(find: Author)]
pub struct Thing {
    pub id: Id<Thing>,
    pub find_id: Option<Id<Author>>,
}

fn main() {}
