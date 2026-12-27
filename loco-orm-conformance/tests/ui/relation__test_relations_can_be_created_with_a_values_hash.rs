// relation_test.rb:211 `Relation.new(FakeKlass, values: { select: [:foo] })` builds a relation from a hash of
// clause names. A query is built by its typed methods; there is no constructor from a hash of values.

use loco_orm::prelude::*;

#[model(table_name = "posts")]
pub struct Post {
    pub id: Id<Post>,
}

fn main() {
    let _ = Post::query().with_values("select", ["foo"]);
}
// probe-expects: E0599
