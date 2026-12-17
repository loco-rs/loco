// batches_test.rb:171 `test_each_should_raise_if_order_is_invalid`: Rails raises ArgumentError
// for `order: :invalid` at run time. A batch walk takes a `BatchOrder` (Asc or Desc), so any
// other value does not compile (D205, SPEC §12 type-guaranteed).

use loco_orm::prelude::*;
use loco_orm_conformance::models::Post;

fn main() {
    let _ = Post::query().batch_size(1).in_batches().order("invalid");
}
