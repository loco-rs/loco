// connection_adapters/connection_handler_test.rb:327: `klass2.remove_connection` leaves `ActiveRecord::Base`'s pool alone. connections belong to a `Db` value the caller holds, not to a model class: a class has no pool to establish, remove, or name (D61).

use loco_orm_conformance::models::Post;
use loco_orm_conformance::prelude::*;

fn main() {
    let _ = Post::remove_connection();
}

// probe-expects: E0599
