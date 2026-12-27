//! `types_test.rb` (D531).
use loco_orm::types::Attr;
use loco_orm_conformance::ar::assoc::py::*;
use loco_orm_conformance::prelude::*;

/// `Class.new(Type::Value) { def serialize(_) = raise }`: a user type whose `serialize` raises,
/// over an attribute assigned twice (`types_test.rb:8`). The value the type refuses is held as the
/// model's value (`Bind::Held`), so it can be reassigned and read back; only a write fails.
#[tokio::test]
async fn types__test_attributes_which_are_invalid_for_database_can_still_be_reassigned() {
    let _cx = Cx::new(&[]).await;
    let record = PyInvalid::new()
        .set(
            PyInvalid::inferred_string,
            Attr::<InvalidForDatabase>("foo".to_owned()),
        )
        .set(
            PyInvalid::inferred_string,
            Attr::<InvalidForDatabase>("bar".to_owned()),
        );
    check(
        "L22",
        &record.attribute(PyInvalid::inferred_string).map(|a| a.0),
    );
}
