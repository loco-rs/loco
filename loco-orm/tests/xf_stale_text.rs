//! `StaleObjectError` text (Rails `locking/optimistic.rb`: `Attempted to #{action} a stale object: #{class}.`), D2512.

use loco_orm::Error;

#[test]
fn stale_message_is_rails() {
    let update = Error::Stale {
        model: "Item",
        key: "Id(4)".into(),
        action: "update",
    };
    let destroy = Error::Stale {
        model: "Item",
        key: "Id(4)".into(),
        action: "destroy",
    };
    assert_eq!(
        update.to_string(),
        "Attempted to update a stale object: Item."
    );
    assert_eq!(
        destroy.to_string(),
        "Attempted to destroy a stale object: Item."
    );
}
