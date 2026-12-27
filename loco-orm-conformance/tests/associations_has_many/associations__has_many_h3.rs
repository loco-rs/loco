//! `associations/has_many_associations_test.rb`: the rows of unit H3 (D166).
//!
//! `speedometer.minivans.where(color: "blue").create(data)` with an array of shapes is
//! `speedometer.related(HSpeedometer::minivans).filter(..).create_all(data, &tx)`: every row
//! starts with the owner key and the `where` value. Setup `INSERT`s differ in their `RETURNING`
//! list (a keyless `minivans`), so the SQL is not compared; the values are.
use loco_orm_conformance::ar::assoc::h3::*;
use loco_orm_conformance::prelude::*;

/// `fixtures :accounts, :categories, :companies, ..` (`has_many_associations_test.rb:121`); the
/// two rows read only the tables they create into.
const FIXTURES: &[&str] = &["speedometers", "minivans"];

async fn create_array(cx: &Cx, l_size: &str, l_names: &str, l_colors: &str) {
    let tx = cx.tx().await;
    let speedometer = HSpeedometer::new()
        .set(HSpeedometer::speedometer_id, "a")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let data = [
        HMinivan::new().set(HMinivan::name, "first"),
        HMinivan::new().set(HMinivan::name, "second"),
    ];
    speedometer
        .related(HSpeedometer::minivans)
        .filter(HMinivan::color.eq("blue"))
        .create_all(data)
        .on(&tx)
        .await
        .unwrap();
    let size = speedometer
        .related(HSpeedometer::minivans)
        .count()
        .on(&tx)
        .await
        .unwrap();
    check(l_size, &(size as i64));
    let found = speedometer
        .related(HSpeedometer::minivans)
        .all()
        .on(&tx)
        .await
        .unwrap();
    let mut names: Vec<_> = found.iter().map(|m| m.name.clone().unwrap()).collect();
    names.sort();
    check(l_names, &names);
    let colors: Vec<_> = found.iter().map(|m| m.color.clone().unwrap()).collect();
    check(l_colors, &colors);
}

#[tokio::test]
async fn associations__has_many_associations__test_create_the_association_with_an_array() {
    let cx = Cx::new(FIXTURES).await;
    create_array(&cx, "L417", "L421", "L422").await;
}

/// `create!` is the same call: a failed create is the `Err` the test unwraps.
#[tokio::test]
async fn associations__has_many_associations__test_create_the_association_with_an_array_2() {
    let cx = Cx::new(FIXTURES).await;
    create_array(&cx, "L430", "L434", "L435").await;
}
