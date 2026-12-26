// has_many_associations_test.rb:2903 `has_many :errors` / `:save` raises `ArgumentError`: the reader would replace a method of
// every record. The names refused here are the methods a loco-orm model has. `errors` and `save` are not among them (the errors
// are on the unsaved record, a write is `create` or `update`), so a relation of that name replaces nothing and is allowed.
// Not refused, though Rails' rule covers them: `destroy` and `valid`, whose reader hides the verb on a loaded record.

use loco_orm::prelude::*;

#[model(table_name = "authors")]
#[has_many(new: Thing)]
pub struct WithNew {
    pub id: Id<WithNew>,
}

#[model(table_name = "authors")]
#[has_many(update: Thing)]
pub struct WithUpdate {
    pub id: Id<WithUpdate>,
}

#[model(table_name = "things")]
pub struct Thing {
    pub id: Id<Thing>,
}

fn main() {}
