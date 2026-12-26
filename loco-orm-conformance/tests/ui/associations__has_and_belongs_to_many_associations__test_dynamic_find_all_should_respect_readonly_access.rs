// has_and_belongs_to_many_associations_test.rb:587 `projects(:active_record).readonly_developers.each { |d| d.save! }` raises ReadOnlyRecord:
// the relation is declared `readonly`, so what it reads are `Readonly` rows, which have no `change`: saving one does not compile.

use loco_orm_conformance::ar::rr::RrProject;
use loco_orm_conformance::prelude::*;

async fn write(tx: &Transaction<'_>, active_record: RrProject) -> Result<()> {
    let developers = active_record.related(RrProject::readonly_developers).all().on(tx).await?;
    for developer in developers {
        developer.change().update().on(tx).await?;
    }
    Ok(())
}

fn main() {}
// probe-expects: E0599
