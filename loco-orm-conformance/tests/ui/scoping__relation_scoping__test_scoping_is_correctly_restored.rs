// scoping/relation_scoping_test.rb:315: `assert_nil Comment.current_scope` reads the ambient scope a block
// leaves behind. A model has no current scope to read: a scope is the `Scoped` value in hand, so there is
// nothing to restore and no accessor for it.

use loco_orm::prelude::*;
use loco_orm_conformance::ar::assoc::t3::Comment;

fn main() {
    let _ = Comment::current_scope();
}
