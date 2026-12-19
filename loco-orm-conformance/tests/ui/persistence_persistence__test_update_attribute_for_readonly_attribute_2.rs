// persistence_test.rb:1106 `test_update_attribute_for_readonly_attribute`: `minivan.update_attribute!(:color, "black")` raises `ActiveRecordError`
// because `attr_readonly :color`. A `#[column(readonly)]` column has no setter on the changeset,
// so the write does not compile.

use loco_orm_conformance::ar::assoc::d2::ReadonlyMinivan;
use loco_orm_conformance::prelude::*;

async fn write(tx: &Transaction<'_>, minivan: ReadonlyMinivan) {
    let _ = minivan.change().set(ReadonlyMinivan::color, "black").update().on(tx).await;
}

fn main() {}
// probe-expects: E0599
