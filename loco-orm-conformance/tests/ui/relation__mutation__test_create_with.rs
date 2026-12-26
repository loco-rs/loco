// relation/mutation_test.rb:108 `test_create_with!`: `relation.create_with!(foo: "bar")` stores a value for an attribute the model need not have. A value of `create_with` is a column of the model, so a column it does not have does not compile.

use loco_orm_conformance::ar::assoc::r1::Post;
use loco_orm_conformance::prelude::*;

fn main() {
    let _ = Post::query().create_with(Post::foo);
}
// probe-expects: E0599
