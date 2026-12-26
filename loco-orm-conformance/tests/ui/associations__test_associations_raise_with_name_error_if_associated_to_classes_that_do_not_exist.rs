// associations_test.rb:811 `ModelAssociatedToClassesThatDoNotExist.new.non_existent_belongs_to_class` (and the `has_one` and the `has_many`) raises `NameError`. The target of a relation is a Rust type: one that does not
// exist does not resolve.

use loco_orm::prelude::*;

#[model(table_name = "things")]
#[belongs_to(ghost: NonExistentClass)]
pub struct Thing {
    pub id: Id<Thing>,
    pub ghost_id: Option<Id<NonExistentClass>>,
}

#[model(table_name = "things")]
#[has_one(phantom: NonExistentHasOneClass, foreign_key = thing_id)]
pub struct HasOneThing {
    pub id: Id<HasOneThing>,
}

#[model(table_name = "things")]
#[has_many(spirits: NonExistentHasManyClass, foreign_key = thing_id)]
pub struct HasManyThing {
    pub id: Id<HasManyThing>,
}

fn main() {}
// probe-expects: E0425
