//! Rails' fixture-id tests (`FixtureSet.identify`, `composite_identify`), as behaviour tests.
//! Expected values are the ones asserted in `activerecord/test/cases/fixtures_test.rb`.
use loco_orm::fixtures::{composite_identify, identify, identify_uuid};

#[test]
fn identifies_strings() {
    assert_eq!(identify("foo"), identify("foo"));
    assert_ne!(identify("foo"), identify("FOO"));
}

#[test]
fn identifies_consistently() {
    assert_eq!(identify("ruby"), 207_281_424);
    assert_eq!(identify("sapphire_2"), 1_066_363_776);
    assert_eq!(
        identify_uuid("daddy").to_string(),
        "f92b6bda-0d0d-5fe1-9124-502b18badded"
    );
    assert_eq!(
        identify_uuid("sonny").to_string(),
        "b4b10018-ad47-595d-b42f-d8bdaa6d01bf"
    );
}

#[test]
fn composite_identify_is_stable_and_positional() {
    assert_eq!(
        composite_identify("label", 3),
        composite_identify("label", 3)
    );
    let two = composite_identify("order", 2);
    let three = composite_identify("order", 3);
    // The first value is identify(label); the key's width only adds positions.
    assert_eq!(two[0], identify("order"));
    assert_ne!(two[1], identify("order"));
    assert_eq!(three[0], identify("order"));
    assert_eq!(&three[..2], &two[..]);
}
