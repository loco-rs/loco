// inverse_associations_test.rb:665 `test_child_instance_should_point_to_parent_without_saving`: Rails shares ONE object between parent and child, so changing it through
// a child's parent on a parent that is not saved (`interest.human`) is seen on the other side. A loaded row is a value and its association accessor hands out `&`:
// there is no instance to share and assigning through the reference does not compile (D110, D2808).

use loco_orm::prelude::*;
use loco_orm_conformance::ar::assoc::i1::*;

async fn shared(db: &Db) -> Result<()> {
    let child = Interest::query().includes(Interest::human).first().on(db).await?.unwrap();
    child.human().unwrap().name = None;
    Ok(())
}

fn main() {}
