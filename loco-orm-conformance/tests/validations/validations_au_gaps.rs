//! Rows of unit AU (D209) triaged to a known gap (validations); see GAPS-PP.
#![allow(non_snake_case)]
use loco_orm_conformance::oracle::{known_gap, Dialect};

fn gap(slug: &str) -> bool {
    known_gap(Dialect::Sqlite, slug) || known_gap(Dialect::Postgres, slug)
}

#[tokio::test]
async fn validations__absence_validation__test_has_one_marked_for_destruction() {
    // validations/absence_validation_test.rb:20: `mark_for_destruction` on a record that was never saved (`boy.interests << [Interest.new]`, `face.mark_for_destruction`) and `valid?` over the in-memory association; `Destroy` wraps a stored record, and an association presence/absence rule has no counterpart (`#[validate]` is on columns).
    if gap("association-target-memory") {
        return;
    }
    unreachable!("known gap: association-target-memory");
}

#[tokio::test]
async fn validations__absence_validation__test_has_many_marked_for_destruction() {
    // validations/absence_validation_test.rb:34: `mark_for_destruction` on a record that was never saved (`boy.interests << [Interest.new]`, `face.mark_for_destruction`) and `valid?` over the in-memory association; `Destroy` wraps a stored record, and an association presence/absence rule has no counterpart (`#[validate]` is on columns).
    if gap("association-target-memory") {
        return;
    }
    unreachable!("known gap: association-target-memory");
}

#[tokio::test]
async fn validations__association_validation__test_validates_associated_marked_for_destruction() {
    // validations/association_validation_test.rb:40: `mark_for_destruction` on a record that was never saved (`boy.interests << [Interest.new]`, `face.mark_for_destruction`) and `valid?` over the in-memory association; `Destroy` wraps a stored record, and an association presence/absence rule has no counterpart (`#[validate]` is on columns).
    if gap("association-target-memory") {
        return;
    }
    unreachable!("known gap: association-target-memory");
}

#[tokio::test]
async fn validations__presence_validation__test_validates_presence_of_has_one_marked_for_destruction(
) {
    // validations/presence_validation_test.rb:31: `mark_for_destruction` on a record that was never saved (`boy.interests << [Interest.new]`, `face.mark_for_destruction`) and `valid?` over the in-memory association; `Destroy` wraps a stored record, and an association presence/absence rule has no counterpart (`#[validate]` is on columns).
    if gap("association-target-memory") {
        return;
    }
    unreachable!("known gap: association-target-memory");
}

#[tokio::test]
async fn validations__presence_validation__test_validates_presence_of_has_many_marked_for_destruction(
) {
    // validations/presence_validation_test.rb:42: `mark_for_destruction` on a record that was never saved (`boy.interests << [Interest.new]`, `face.mark_for_destruction`) and `valid?` over the in-memory association; `Destroy` wraps a stored record, and an association presence/absence rule has no counterpart (`#[validate]` is on columns).
    if gap("association-target-memory") {
        return;
    }
    unreachable!("known gap: association-target-memory");
}
