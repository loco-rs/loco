// inverse_associations_test.rb:1017 `test_with_has_many_inversing_should_try_to_set_inverse_instances_when_the_inverse_is_a_has_many`: Rails shares ONE object between parent and child, so changing it through
// a parent's has_many child (`human.interests`) is seen on the other side. A loaded row is a value and its association accessor hands out `&`:
// there is no instance to share and assigning through the reference does not compile (D110, D2807).

use loco_orm::prelude::*;
use loco_orm_conformance::ar::assoc::i1::*;

async fn shared(db: &Db) -> Result<()> {
    let parent = Human::query().includes(Human::interests).first().on(db).await?.unwrap();
    parent.interests()[0].topic = None;
    Ok(())
}

fn main() {}
