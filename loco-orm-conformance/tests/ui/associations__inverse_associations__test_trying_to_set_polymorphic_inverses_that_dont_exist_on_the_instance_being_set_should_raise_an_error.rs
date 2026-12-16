// inverse_associations_test.rb:1049 `trying_to_set_polymorphic_inverses_that_dont_exist_on_the_instance_being_set_should_raise_an_error`: Rails raises
// `InverseOfAssociationNotFoundError` when the association is first used. `inverse_of` names a
// relation, and the macro checks it when the model compiles, so an inverse naming a relation that points elsewhere (here `Human::interests`, which reaches `Interest`, not `Face`) does not satisfy the relation bound.

use loco_orm::prelude::*;

#[model(table_name = "humans")]
#[has_many(interests: Interest, foreign_key = human_id)]
pub struct Human {
    pub id: Id<Human>,
}

#[model(table_name = "interests")]
#[belongs_to(human: Human)]
pub struct Interest {
    pub id: Id<Interest>,
    pub human_id: Option<Id<Human>>,
}

#[model(table_name = "faces")]
#[belongs_to(human: Human, inverse_of = interests)]
pub struct Face {
    pub id: Id<Face>,
    pub human_id: Option<Id<Human>>,
}

fn main() {}
