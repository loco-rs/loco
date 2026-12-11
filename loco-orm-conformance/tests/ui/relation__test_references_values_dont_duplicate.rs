// relation_test.rb:165 `relation.references(:foo).references(:foo)` names a table by symbol. `references` takes a
// relation of the model (or `()`), whose table it is: a name that is no relation does not compile.

use loco_orm::prelude::*;

#[model(table = "posts")]
pub struct Post {
    pub id: Id<Post>,
}

fn main() {
    let _ = Post::query().references("foo");
}
