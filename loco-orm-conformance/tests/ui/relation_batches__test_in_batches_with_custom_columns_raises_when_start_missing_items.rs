// batches_test.rb:829 `test_in_batches_with_custom_columns_raises_when_start_missing_items`:
// `Post.in_batches(start: 1, cursor: [:author_id, :id])` raises ArgumentError at run time
// (":start must contain one value per cursor column"). A cursor of two columns takes a pair as
// `start`, so one value does not compile (D205, type-guaranteed).

use loco_orm::prelude::*;
use loco_orm_conformance::models::Post;

fn main() {
    let _ = Post::query()
        .batch_size(1).in_batches()
        .cursor((Post::author_id, Post::id))
        .start(1);
}
