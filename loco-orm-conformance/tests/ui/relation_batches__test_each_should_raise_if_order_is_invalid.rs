// batches_test.rb:171 `test_each_should_raise_if_order_is_invalid`: Rails raises ArgumentError
// for `order: :invalid` at run time. A batch walk takes a `BatchOrder` (Asc or Desc), so any
// other value does not compile (D205, SPEC §12 type-guaranteed).

use loco_orm::BatchOrder;
use loco_orm_conformance::models::Post;

fn main() {
    let _ = Post::query().select(Post::title).in_batches(1).order("invalid");
    let _: Option<BatchOrder> = None;
}
