// inverse_associations_test.rb:412 `trying_to_use_inverses_that_dont_exist_should_raise_an_error`: Rails raises
// `InverseOfAssociationNotFoundError` when the association is first used. `inverse_of` names a
// relation, and the macro checks it when the model compiles, so a relation the other model does not have is an unresolved name.

use loco_orm::prelude::*;

#[model(table_name = "humans")]
#[has_one(confused_face: Face, foreign_key = human_id, inverse_of = confused_human)]
pub struct Human {
    pub id: Id<Human>,
}

#[model(table_name = "faces")]
#[belongs_to(human: Human)]
pub struct Face {
    pub id: Id<Face>,
    pub human_id: Option<Id<Human>>,
}

fn main() {}
// probe-expects: E0425
