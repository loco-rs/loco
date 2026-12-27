// belongs_to_associations_test.rb: `belongs_to :errors` / `:save` raises `ArgumentError` because a record has methods of those names. A loco-orm record has none, so both names are allowed; the names that clash are the model's own. A relation named `find` expands to `pub const find` next to the model verb of the same name.

use loco_orm::prelude::*;

#[model(table_name = "authors")]
pub struct Author {
    pub id: Id<Author>,
}

#[model(table_name = "things")]
#[belongs_to(find: Author)]
pub struct Thing {
    pub id: Id<Thing>,
    pub find_id: Option<Id<Author>>,
}

fn main() {}
