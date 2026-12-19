// persistence_test.rb:1364 `test_update_columns_with_one_readonly_attribute`: `minivan.update_columns(name: "My old minivan", color: "black")` raises `ActiveRecordError`
// because `attr_readonly :color`. A `#[column(readonly)]` column has no setter on the changeset,
// so the write does not compile.

use loco_orm_conformance::ar::assoc::d2::ReadonlyMinivan;
use loco_orm_conformance::prelude::*;

async fn write(tx: &Transaction<'_>, minivan: ReadonlyMinivan) {
    let _ = minivan.change().set(ReadonlyMinivan::name, "My old minivan").set(ReadonlyMinivan::color, "black").update().on(tx).await;
}

fn main() {}
// probe-expects: E0599
