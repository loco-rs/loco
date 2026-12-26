// inverse_associations_test.rb:496 `test_parent_instance_should_be_shared_with_newly_created_via_bang_method_child`: Rails shares ONE object between parent and child, so changing it through
// a child's parent (`interest.human`) is seen on the other side. A loaded row is a value and its association accessor hands out `&`:
// there is no instance to share and assigning through the reference does not compile (D110, D2807).

use loco_orm::prelude::*;
use loco_orm_conformance::ar::assoc::i1::*;

async fn shared(db: &Db) -> Result<()> {
    let child = Interest::query().includes(Interest::human).first().on(db).await?.unwrap();
    child.human().unwrap().name = None;
    Ok(())
}

fn main() {}
