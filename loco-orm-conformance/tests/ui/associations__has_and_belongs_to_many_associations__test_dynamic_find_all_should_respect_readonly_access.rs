// has_and_belongs_to_many_associations_test.rb:587 `projects(:active_record).readonly_developers.each { |d| d.save! }` raises ReadOnlyRecord:
// a developer read through a `readonly` association is a readonly row. A `Readonly` row has no `change`, so saving it does not compile.

use loco_orm_conformance::ar::assoc::h1::Developer;
use loco_orm_conformance::prelude::*;

async fn write(tx: &Transaction<'_>, developer: loco_orm::Readonly<Developer>) {
    let _ = developer.change().update(tx).await;
}

fn main() {}
// probe-expects: E0599
