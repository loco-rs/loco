// batches_test.rb:835 `test_in_batches_with_custom_columns_raises_when_finish_missing_items`:
// `Post.in_batches(finish: 10, cursor: [:author_id, :id])` raises ArgumentError at run time
// (":finish must contain one value per cursor column"). A cursor of two columns takes a pair as
// `finish`, so one value does not compile (D205, type-guaranteed).

use loco_orm::prelude::*;
use loco_orm_conformance::models::Post;

fn main() {
    let _ = Post::query()
        .batch_size(1).in_batches()
        .cursor((Post::author_id, Post::id))
        .finish(10);
}
