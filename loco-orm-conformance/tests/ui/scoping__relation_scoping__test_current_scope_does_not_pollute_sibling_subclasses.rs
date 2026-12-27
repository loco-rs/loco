// relation_scoping_test.rb:295 `Comment.none.scoping { SpecialComment.all.any? }`: the scope of a class reaches its subclasses and
// not its siblings. A scope is a `Scoped<M>` in hand and is applied to queries of `M` only, so one of `Comment` reaches no
// other type.
use loco_orm::prelude::*;
use loco_orm_conformance::ar::assoc::t3::{Comment, VerySpecialComment};

fn main() {
    let scope = Comment::query().none().scoping();
    let _ = scope.apply(Comment::query());
    let _ = scope.apply(VerySpecialComment::query());
}
