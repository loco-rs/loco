// connection_adapters/connection_handler_test.rb:282: `klass2.establish_connection(..)` gives a subclass its own pool and `remove_connection` switches it back. connections belong to a `Db` value the caller holds, not to a model class: a class has no pool to establish, remove, or name (D61).

use loco_orm_conformance::models::Post;
use loco_orm_conformance::prelude::*;

fn main() {
    let _ = Post::establish_connection();
}

// probe-expects: E0599
