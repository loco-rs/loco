// relation/mutation_test.rb:143 `test_regroup!`: `group("foo").regroup!("bar")` names columns by text. A grouping key is a column of the model (`Select::regroup(Post::title)`), so a name the table does not have does not compile.

use loco_orm_conformance::ar::assoc::r1::Post;
use loco_orm_conformance::prelude::*;

fn main() {
    let _ = Post::query().group_by(Post::title).regroup(Post::bar);
}
// probe-expects: E0599
