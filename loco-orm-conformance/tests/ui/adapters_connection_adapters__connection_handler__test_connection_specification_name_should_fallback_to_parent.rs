// connection_adapters/connection_handler_test.rb:303: `connection_specification_name` of a class falls back to its parent class's. connections belong to a `Db` value the caller holds, not to a model class: a class has no pool to establish, remove, or name (D61).

use loco_orm_conformance::models::Post;
use loco_orm_conformance::prelude::*;

fn main() {
    let _ = Post::connection_specification_name();
}

// probe-expects: E0599
