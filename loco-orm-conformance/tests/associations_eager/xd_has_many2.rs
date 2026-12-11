//! `associations/has_many_associations_test.rb`, rows that were `na` (SPRINT, XD): new records in
//! a collection's target (`Graph` for an unsaved owner, `Collection` for a stored one).
use loco_orm_conformance::ar::assoc::h3::{HMinivan, HSpeedometer};
use loco_orm_conformance::ar::assoc::{Client, Company};
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn associations__has_many_associations__test_deleting_before_save() {
    let cx = Cx::new(&["companies"]).await;
    let _tx = cx.tx().await;
    // `new_firm.clients_of_firm.build("name" => "Another Client")`, then `delete(new_client)`.
    let graph = Graph::create(Company::new().name("A New Firm, Inc.")).has_many(
        Company::clients_of_firm,
        Client::new().name("Another Client"),
    );
    check("L1291", &(graph.attached(Company::clients_of_firm) as i64));
    let graph = graph.detach(
        Company::clients_of_firm,
        Client::new().name("Another Client"),
    );
    check("L1293", &(graph.attached(Company::clients_of_firm) as i64));
}

async fn minivans_of_new_speedometer(l_size: &str, l_saved: &str, l_names: &str, l_colors: &str) {
    let cx = Cx::new(&["speedometers", "minivans"]).await;
    let tx = cx.tx().await;
    let speedometer = HSpeedometer::new()
        .speedometer_id("a")
        .create(&tx)
        .await
        .unwrap();
    // `speedometer.minivans.where(color: "blue").build([{name: "first"}, {name: "second"}])`: the
    // relation's `where` and the owner's key are the new rows' starting values; a minivan has no
    // key, so the shapes are built from the scoped query.
    let scoped = speedometer
        .related(HSpeedometer::minivans)
        .filter(HMinivan::color.eq("blue"));
    let shapes = scoped.build_many([
        HMinivan::new().name("first"),
        HMinivan::new().name("second"),
    ]);
    check(l_size, &(shapes.len() as i64));
    // `speedometer.save`
    let saved = scoped
        .create_many(
            [
                HMinivan::new().name("first"),
                HMinivan::new().name("second"),
            ],
            &tx,
        )
        .await;
    check(l_saved, &saved.is_ok());
    let mut minivans = speedometer
        .related(HSpeedometer::minivans)
        .all(&tx)
        .await
        .unwrap();
    minivans.sort_by(|a, b| a.name.cmp(&b.name));
    check(
        l_names,
        &minivans
            .iter()
            .map(|m| m.name.clone().unwrap_or_default())
            .collect::<Vec<_>>(),
    );
    check(
        l_colors,
        &minivans
            .iter()
            .map(|m| m.color.clone().unwrap_or_default())
            .collect::<Vec<_>>(),
    );
}

#[tokio::test]
async fn associations__has_many_associations__test_build_the_association_with_an_array() {
    minivans_of_new_speedometer("L389", "L390", "L394", "L395").await;
}

#[tokio::test]
async fn associations__has_many_associations__test_new_the_association_with_an_array() {
    minivans_of_new_speedometer("L403", "L404", "L408", "L409").await;
}
