// relation_test.rb:158 `relation.references(:foo).references(:omg, :lol)` names tables by symbol. `references` takes a
// relation of the model (or `()`), whose table it is: a name that is no relation does not compile.

use loco_orm::prelude::*;

#[model(table = "posts")]
pub struct Post {
    pub id: Id<Post>,
}

fn main() {
    let _ = Post::query().references("foo");
}
