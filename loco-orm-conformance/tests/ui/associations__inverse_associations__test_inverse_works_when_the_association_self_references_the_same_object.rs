// inverse_associations_test.rb:698 `test_inverse_works_when_the_association_self_references_the_same_object`: a comment and its child's `parent` are
// ONE object, so `comment.body = "OMG"` is seen as `comment.children.first.parent.body`. A loaded row is a value and an association accessor hands
// out `&`: there is no instance to share and assigning through the reference does not compile (D110, D2808).

use loco_orm::prelude::*;
use loco_orm_conformance::ar::assoc::xi::SelfComment;

async fn shared(db: &Db) -> Result<()> {
    let comment = SelfComment::query().includes(SelfComment::children).first().on(db).await?.unwrap();
    comment.children()[0].parent().unwrap().body = String::new();
    Ok(())
}

fn main() {}
