// inverse_associations_test.rb:661 `trying_to_use_inverses_that_dont_exist_should_raise_an_error`: Rails raises
// `InverseOfAssociationNotFoundError` when the association is first used. `inverse_of` names a
// relation, and the macro checks it when the model compiles, so a has_many inverse that the other model does not have is an unresolved name.

use loco_orm::prelude::*;

#[model(table_name = "humans")]
#[has_many(secret_interests: Interest, foreign_key = human_id, inverse_of = secret_human)]
pub struct Human {
    pub id: Id<Human>,
}

#[model(table_name = "interests")]
#[belongs_to(human: Human)]
pub struct Interest {
    pub id: Id<Interest>,
    pub human_id: Option<Id<Human>>,
}

fn main() {}
// probe-expects: E0425
