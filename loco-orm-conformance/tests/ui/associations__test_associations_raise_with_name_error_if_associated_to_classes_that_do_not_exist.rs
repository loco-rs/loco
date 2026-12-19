// associations_test.rb:811 `ModelAssociatedToClassesThatDoNotExist.new.non_existent_belongs_to_class` raises `NameError`. The target of a relation is a Rust type: one that does not
// exist does not resolve.

use loco_orm::prelude::*;

#[model(table_name = "things")]
#[belongs_to(ghost: NonExistentClass)]
pub struct Thing {
    pub id: Id<Thing>,
    pub ghost_id: Option<Id<NonExistentClass>>,
}

fn main() {}
// probe-expects: E0425
