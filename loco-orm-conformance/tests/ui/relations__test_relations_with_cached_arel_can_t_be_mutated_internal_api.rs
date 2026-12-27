// relations_test.rb:2159 `relation.arel; relation.limit!(5)` raises UnmodifiableRelation: a relation whose arel was built is frozen.
// A query is a value that `limit` consumes: through a shared reference it cannot be changed, so rustc rejects the mutation.

use loco_orm::prelude::*;

#[model(table_name = "posts")]
pub struct Post {
    pub id: Id<Post>,
    pub title: String,
}

fn mutate(relation: &Query<Post>) {
    let _ = relation.limit(5);
}

fn main() {}
