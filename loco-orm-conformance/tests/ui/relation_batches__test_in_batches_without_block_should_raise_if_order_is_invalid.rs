// batches_test.rb:179 `test_in_batches_without_block_should_raise_if_order_is_invalid`: the same
// rule for the walk that hands over relations; `orders` takes `BatchOrder`s only.

use loco_orm::prelude::*;
use loco_orm_conformance::models::Post;

fn main() {
    let _ = Post::query().batch_size(1).in_batches().orders(["asc", "invalid"]);
}
