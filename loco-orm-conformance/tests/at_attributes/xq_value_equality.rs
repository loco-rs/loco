//! `aggregations_test.rb` value-object equality rows (D3605): a `composed_of` value compares by
//! value (`GpsLocation#==` compares latitude and longitude; the Rust value's `PartialEq` compares
//! the same text). The recorded value is the second operand.
use loco_orm_conformance::ar::assoc::q3::GpsLocation;
use loco_orm_conformance::prelude::*;

fn gps(text: &str) -> GpsLocation {
    GpsLocation {
        gps_location: text.to_owned(),
    }
}

/// The value object as Rails recorded it.
fn object(gps: &GpsLocation) -> serde_json::Value {
    serde_json::json!({
        "__object": "GpsLocation",
        "ivars": { "@gps_location": gps.gps_location },
    })
}

#[tokio::test]
async fn aggregations__test_gps_equality() {
    let _cx = Cx::new(&[]).await;
    let same = gps("39x110") == gps("39x110");
    check("L64", &same.then(|| object(&gps("39x110"))));
}

#[tokio::test]
async fn aggregations__test_gps_inequality() {
    let _cx = Cx::new(&[]).await;
    let differ = gps("39x110") != gps("39x111");
    check("L68", &differ.then(|| object(&gps("39x111"))));
}
