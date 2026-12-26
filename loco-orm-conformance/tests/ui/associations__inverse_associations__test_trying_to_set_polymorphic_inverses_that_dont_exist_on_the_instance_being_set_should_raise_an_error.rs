// inverse_associations_test.rb:1049 `trying_to_set_polymorphic_inverses_that_dont_exist_on_the_instance_being_set_should_raise_an_error`: `Face.first.polymorphic_human
// = Human.first` is fine, and assigning `Interest.first` raises `InverseOfAssociationNotFoundError`, because `Interest` has no `polymorphic_face`. A
// `#[polymorphic(..)]` field names the models it can hold, so there is no variant for an `Interest`.

use loco_orm_conformance::ar::assoc::i1::{Face, FacePolymorphicHuman, Human, Interest};

fn assign(face: &mut Face, human: &Human, interest: &Interest) {
    face.polymorphic_human = Some(FacePolymorphicHuman::Human(human.id));
    face.polymorphic_human = Some(FacePolymorphicHuman::Interest(interest.id));
}

fn main() {}
// probe-expects: E0599
