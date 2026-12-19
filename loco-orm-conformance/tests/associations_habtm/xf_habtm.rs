//! XF: habtm rows that were na(R17) (D2529).

use loco_orm_conformance::ar::assoc::h1::{Developer, Project};
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn associations__has_and_belongs_to_many_associations__test_has_and_belongs_to_many_while_partial_inserts_false(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    // `ActiveRecord::Base.partial_inserts = false`, then `developer.projects << Project.new(..)`
    // and `developer.save`. An insert here writes the columns it was given and the database's
    // defaults fill the rest (the same row Rails writes with every column), so the save is the
    // plain graph save.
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
