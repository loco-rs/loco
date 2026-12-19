// dup_test.rb:24 `test_is_readonly`: `topic.readonly!; duped = topic.dup` is `readonly?`, so saving it raises `ReadOnlyRecord`.
// A `Readonly` row's clone is a `Readonly`; it has no `change`, so writing the copy does not compile.

use loco_orm_conformance::models::Topic;
use loco_orm_conformance::prelude::*;

async fn write(tx: &Transaction<'_>, topic: loco_orm::Readonly<Topic>) {
    let duped = topic.clone();
    let _ = duped.change().update(tx).await;
}

fn main() {}
// probe-expects: E0599
