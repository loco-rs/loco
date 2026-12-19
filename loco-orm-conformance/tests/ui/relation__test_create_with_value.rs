// relation_test.rb:113 `test_create_with_value`: `relation.create_with_value = { hello: "world" }` sets a value for an attribute the model does not have. A `create_with` value is a column of the model; `hello` does not compile.

use loco_orm_conformance::ar::assoc::r1::Post;
use loco_orm_conformance::prelude::*;

fn main() {
    let _ = Post::query().create_with(Post::hello);
}
// probe-expects: E0599
