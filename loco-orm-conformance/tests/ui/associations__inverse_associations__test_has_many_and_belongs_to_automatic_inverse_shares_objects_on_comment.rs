// inverse_associations_test.rb:189 `test_has_many_and_belongs_to_automatic_inverse_shares_objects_on_comment`: Rails shares ONE object between parent and child, so changing it through
// a child's parent (`rating.comment`) is seen on the other side. A loaded row is a value and its association accessor hands out `&`:
// there is no instance to share and assigning through the reference does not compile (D110, D2807).

use loco_orm::prelude::*;
use loco_orm_conformance::ar::assoc::i1::*;

async fn shared(db: &Db) -> Result<()> {
    let child = Rating::query().includes(Rating::comment).first().on(db).await?.unwrap();
    child.comment().unwrap().body = String::new();
    Ok(())
}

fn main() {}
