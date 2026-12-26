//! XF: habtm rows that were na(R17) (D2529).

use loco_orm_conformance::ar::assoc::h1::{Developer, Project};
use loco_orm_conformance::oracle::{known_gap, Dialect as TestDialect};
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn associations__has_and_belongs_to_many_associations__test_has_and_belongs_to_many_while_partial_inserts_false(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    // `ActiveRecord::Base.partial_inserts = false` writes every column, for the developer, the project and the join
    // row. There is no such setting: an insert names the columns it was given.
    if known_gap(TestDialect::Sqlite, "partial-inserts-setting")
        || known_gap(TestDialect::Postgres, "partial-inserts-setting")
    {
        return;
    }
    let saved = Graph::create(Developer::new().set(Developer::name, "Mehmet Emin İNAÇ"))
        .habtm(
            Developer::projects,
            Project::new().set(Project::name, "Bounty"),
        )
        .save()
        .on(&tx)
        .await;
    check("L990", &saved.is_ok());
}
