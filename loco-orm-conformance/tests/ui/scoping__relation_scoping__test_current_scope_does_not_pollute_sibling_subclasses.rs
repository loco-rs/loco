// scoping/relation_scoping_test.rb:295: `Comment.none.scoping { SpecialComment.all.any? }` reads the scope a
// block sets on a base class through its subclasses by an ambient current scope. A scope here is the
// `Scoped<M>` value of one model: it names its model, so a scope on `Comment` is not one on `SpecialComment`.

use loco_orm::prelude::*;
use loco_orm::Scoped;
use loco_orm_conformance::ar::assoc::t3::Comment;
use loco_orm_conformance::ar::assoc::ah::AhSpecialComment;

fn main() {
    let _: Scoped<AhSpecialComment> = Comment::query().scoping();
}
