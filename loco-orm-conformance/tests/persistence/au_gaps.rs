//! Rows of unit AU (D209) triaged to a known gap (persistence); see GAPS-PP.
#![allow(non_snake_case)]
use loco_orm_conformance::oracle::{known_gap, Dialect};

fn gap(slug: &str) -> bool {
    known_gap(Dialect::Sqlite, slug) || known_gap(Dialect::Postgres, slug)
}

#[tokio::test]
async fn timestamp__test_saving_a_new_record_belonging_to_invalid_parent_with_touch_should_not_raise_exception() {
    // timestamp_test.rb:328: `Pet.new(owner: invalid_owner).save!` leaves the owner new without raising; the A5 belongs_to-with-invalid-parent behaviour is built, but the Owner/Pet models with `touch` are not; not ported.
    if gap("autosave-loaded-target") {
        return;
    }
    unreachable!("known gap: autosave-loaded-target");
}

