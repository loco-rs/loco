//! `aggregations_test.rb` value-object equality rows (D3605): a `composed_of` value compares by
//! value (`GpsLocation#==` compares latitude and longitude; the Rust value's `PartialEq` compares
//! the same text). Rails records the operands as opaque, so the comparison is checked.
use loco_orm_conformance::ar::assoc::q3::GpsLocation;
use loco_orm_conformance::oracle::check_held;
use loco_orm_conformance::prelude::*;

fn gps(text: &str) -> GpsLocation {
    GpsLocation {
        gps_location: text.to_owned(),
    }
}

#[tokio::test]
async fn aggregations__test_gps_equality() {
    let _cx = Cx::new(&[]).await;
    check_held("L64", &["assert_equal"], gps("39x110") == gps("39x110"));
}

#[tokio::test]
async fn aggregations__test_gps_inequality() {
    let _cx = Cx::new(&[]).await;
    check_held("L68", &["refute_equal"], gps("39x110") != gps("39x111"));
}
