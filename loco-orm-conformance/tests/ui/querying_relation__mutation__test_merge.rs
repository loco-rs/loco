// relation/mutation_test.rb:114 `relation.merge!(select: :foo)`: Rails merges a Hash of query
// options. A query merges another query, or a closure with `merge_with`; a list of option
// names is neither, so rustc rejects it (D3507).

use loco_orm::prelude::*;

#[model(table_name = "posts")]
pub struct Post {
    pub id: Id<Post>,
    pub title: String,
}

fn main() {
    let _ = Post::query().merge([("select", "foo")]);
}
