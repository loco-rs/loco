// scoping/relation_scoping_test.rb:324: `Comment.all.what_are_you` calls a class method on a relation, which
// Rails forwards to the model inside a `scoping` block. A query has no methods of its own beyond the typed
// builders: a class method is a function on the model, reached by its name.

use loco_orm::prelude::*;
use loco_orm_conformance::ar::assoc::t3::Comment;

fn main() {
    let _ = Comment::query().what_are_you();
}
// probe-expects: E0599
