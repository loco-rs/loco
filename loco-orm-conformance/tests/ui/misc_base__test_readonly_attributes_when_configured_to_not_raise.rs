// base_test.rb:798 `post.title = "changed via assignment"` (and `write_attribute`, `assign_attributes`,
// `update`) on a `NonRaisingPost` (`raise_on_assign_to_attr_readonly = false`) is silently ignored
// for `attr_readonly :title`. A `#[column(readonly)]` column has no setter on the changeset, so
// the write does not compile, whether Rails would raise or ignore it.

use loco_orm_conformance::ar::assoc::bm_a::ReadonlyTitlePost;
use loco_orm_conformance::prelude::*;

async fn write(tx: &Transaction<'_>, post: ReadonlyTitlePost) {
    let _ = post
        .change()
        .set(ReadonlyTitlePost::title, "changed via assignment")
        .update().on(tx)
        .await;
}

fn main() {}
// probe-expects: E0599
