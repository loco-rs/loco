// inverse_associations_test.rb:1044 `trying_to_set_polymorphic_inverses_that_dont_exist_at_all_should_raise_an_error`: Rails raises
// `InverseOfAssociationNotFoundError` when the association is first used. `inverse_of` names a
// relation, and the macro checks it when the model compiles, so a polymorphic inverse that no model has is an unresolved name.

use loco_orm::prelude::*;

#[model(table_name = "humans")]
#[has_one(face: Face, foreign_key = human_id)]
pub struct Human {
    pub id: Id<Human>,
}

#[model(table_name = "faces")]
#[belongs_to(puzzled_human: Human, foreign_key = human_id, inverse_of = puzzled_polymorphic_face)]
pub struct Face {
    pub id: Id<Face>,
    pub human_id: Option<Id<Human>>,
}

fn main() {}
// probe-expects: E0425
