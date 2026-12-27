// inverse_associations_test.rb:957 `test_child_instance_should_be_shared_with_replaced_via_accessor_parent`: Rails shares ONE object between parent and child, so changing it through
// a parent's polymorphic child (`human.polymorphic_face`) is seen on the other side. A loaded row is a value and its association accessor hands out `&`:
// there is no instance to share and assigning through the reference does not compile (D110, D2807).

use loco_orm::prelude::*;
use loco_orm_conformance::ar::assoc::i1::*;

async fn shared(db: &Db) -> Result<()> {
    let parent = Human::query().includes(Human::polymorphic_face).first().on(db).await?.unwrap();
    parent.polymorphic_face().unwrap().description = None;
    Ok(())
}

fn main() {}
