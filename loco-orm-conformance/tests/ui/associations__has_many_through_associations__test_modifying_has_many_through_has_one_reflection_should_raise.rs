// has_many_through_associations_test.rb `test_modifying_has_many_through_has_one_reflection_should_raise`:
// `authors(:david).very_special_comments` goes through `posts` to `Post#very_special_comment`, a `has_one`;
// `=`, `<<` and `delete` raise `HasManyThroughCantAssociateThroughHasOneOrManyReflection`. The source is
// not a `belongs_to`: no writer compiles (D220).

use loco_orm::prelude::*;
use loco_orm_conformance::ar::assoc::t3::{Author, VerySpecialComment};

async fn probe(db: &Db, david: &Author, gorp: &VerySpecialComment, eep: &VerySpecialComment) {
    let _ = david.assoc(Author::very_special_comments).replace(&[gorp.clone(), eep.clone()], db).await;
    let _ = david.assoc(Author::very_special_comments).push(gorp, db).await;
    let _ = david.assoc(Author::very_special_comments).delete(gorp, db).await;
}

fn main() {}
