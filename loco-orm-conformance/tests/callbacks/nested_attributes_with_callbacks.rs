//! Rows of unit AU (D209) triaged to a known gap (callbacks); see GAPS-PP.
#![allow(non_snake_case)]
use loco_orm_conformance::ar::au::*;
use loco_orm_conformance::oracle::{known_gap, Dialect};
use loco_orm_conformance::prelude::*;

/// `setup`: a saved pirate with `Bird1` and `Bird2`; the callback log starts empty.
async fn pirate_with_two_birds(tx: &Transaction<'_>) -> (AuPirate, Vec<AuBird>) {
    let pirate = AuPirate::new()
        .catchphrase("Don't call me!")
        .create(tx)
        .await
        .unwrap();
    let mut birds = Vec::new();
    for name in ["Bird1", "Bird2"] {
        birds.push(
            AuBird::new()
                .name(name)
                .pirate_id(pirate.id)
                .create(tx)
                .await
                .unwrap(),
        );
    }
    take_ship_log();
    (pirate, birds)
}

fn gap(slug: &str) -> bool {
    known_gap(Dialect::Sqlite, slug) || known_gap(Dialect::Postgres, slug)
}

#[tokio::test]
async fn nested_attributes_with_callbacks__test_before_add_called_for_new_bird_when_not_loaded() {
    // nested_attributes_with_callbacks_test.rb:65: nested assignment into a loaded or unloaded `birds_with_add` target: the rows assert `loaded?`, the callback log against `@pirate.birds_with_add.to_a - @birds` and the target's records after the assignment; nested attributes here are one graph save with no target to compare.
    if gap("association-target-memory") {
        return;
    }
    unreachable!("known gap: association-target-memory");
}

#[tokio::test]
async fn nested_attributes_with_callbacks__test_before_add_called_for_new_bird_when_loaded() {
    // nested_attributes_with_callbacks_test.rb:71: nested assignment into a loaded or unloaded `birds_with_add` target: the rows assert `loaded?`, the callback log against `@pirate.birds_with_add.to_a - @birds` and the target's records after the assignment; nested attributes here are one graph save with no target to compare.
    if gap("association-target-memory") {
        return;
    }
    unreachable!("known gap: association-target-memory");
}

#[tokio::test]
async fn nested_attributes_with_callbacks__test_before_add_not_called_for_identical_assignment_when_not_loaded(
) {
    // nested_attributes_with_callbacks_test.rb:82: nested assignment into a loaded or unloaded `birds_with_add` target: the rows assert `loaded?`, the callback log against `@pirate.birds_with_add.to_a - @birds` and the target's records after the assignment; nested attributes here are one graph save with no target to compare.
    if gap("association-target-memory") {
        return;
    }
    unreachable!("known gap: association-target-memory");
}

#[tokio::test]
async fn nested_attributes_with_callbacks__test_before_add_not_called_for_identical_assignment_when_loaded(
) {
    // nested_attributes_with_callbacks_test.rb:88: the target is stored rows here, so
    // `@pirate.birds_with_add.to_a - @birds` is the birds that were not there before.
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let (pirate, birds) = pirate_with_two_birds(&tx).await;
    let params: Vec<AuBirdParams> = serde_json::from_str(&format!(
        r#"[{{"id": {}, "name": "Bird1"}}, {{"id": {}, "name": "Bird2"}}]"#,
        birds[0].id.get(),
        birds[1].id.get()
    ))
    .unwrap();
    Graph::of(&pirate)
        .nested(AuPirate::birds_with_add, params)
        .save(&tx)
        .await
        .unwrap();
    let after = AuBird::filter(AuBird::pirate_id.eq(pirate.id))
        .order_by(AuBird::id)
        .all(&tx)
        .await
        .unwrap();
    let new_birds: Vec<_> = after
        .iter()
        .filter(|b| !birds.iter().any(|old| old.id == b.id))
        .collect();
    check("L107", &new_birds);
    check("L108", &take_ship_log());
}

#[tokio::test]
async fn nested_attributes_with_callbacks__test_before_add_not_called_for_destroy_assignment_when_not_loaded(
) {
    // nested_attributes_with_callbacks_test.rb:94: nested assignment into a loaded or unloaded `birds_with_add` target: the rows assert `loaded?`, the callback log against `@pirate.birds_with_add.to_a - @birds` and the target's records after the assignment; nested attributes here are one graph save with no target to compare.
    if gap("association-target-memory") {
        return;
    }
    unreachable!("known gap: association-target-memory");
}

#[tokio::test]
async fn nested_attributes_with_callbacks__test_before_add_not_called_for_deletion_assignment_when_loaded(
) {
    // nested_attributes_with_callbacks_test.rb:100: the target is stored rows here, so
    // `@pirate.birds_with_add.to_a - @birds` is the birds that were not there before.
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let (pirate, birds) = pirate_with_two_birds(&tx).await;
    let params: Vec<AuBirdParams> = serde_json::from_str(&format!(
        r#"[{{"id": {}, "_destroy": true}}]"#,
        birds[1].id.get()
    ))
    .unwrap();
    Graph::of(&pirate)
        .nested(AuPirate::birds_with_add, params)
        .save(&tx)
        .await
        .unwrap();
    let after = AuBird::filter(AuBird::pirate_id.eq(pirate.id))
        .order_by(AuBird::id)
        .all(&tx)
        .await
        .unwrap();
    let new_birds: Vec<_> = after
        .iter()
        .filter(|b| !birds.iter().any(|old| old.id == b.id))
        .collect();
    check("L107", &new_birds);
    check("L108", &take_ship_log());
}

#[tokio::test]
async fn nested_attributes_with_callbacks__test_assignment_updates_records_in_target_when_not_loaded(
) {
    // nested_attributes_with_callbacks_test.rb:113: nested assignment into a loaded or unloaded `birds_with_add` target: the rows assert `loaded?`, the callback log against `@pirate.birds_with_add.to_a - @birds` and the target's records after the assignment; nested attributes here are one graph save with no target to compare.
    if gap("association-target-memory") {
        return;
    }
    unreachable!("known gap: association-target-memory");
}

#[tokio::test]
async fn nested_attributes_with_callbacks__test_assignment_updates_records_in_target_when_loaded() {
    // nested_attributes_with_callbacks_test.rb:119: nested assignment into a loaded or unloaded `birds_with_add` target: the rows assert `loaded?`, the callback log against `@pirate.birds_with_add.to_a - @birds` and the target's records after the assignment; nested attributes here are one graph save with no target to compare.
    if gap("association-target-memory") {
        return;
    }
    unreachable!("known gap: association-target-memory");
}

#[tokio::test]
async fn nested_attributes_with_callbacks__test_assignment_updates_records_in_target_when_not_loaded_and_callback_loads_target(
) {
    // nested_attributes_with_callbacks_test.rb:125: nested assignment into a loaded or unloaded `birds_with_add` target: the rows assert `loaded?`, the callback log against `@pirate.birds_with_add.to_a - @birds` and the target's records after the assignment; nested attributes here are one graph save with no target to compare.
    if gap("association-target-memory") {
        return;
    }
    unreachable!("known gap: association-target-memory");
}

#[tokio::test]
async fn nested_attributes_with_callbacks__test_assignment_updates_records_in_target_when_loaded_and_callback_loads_target(
) {
    // nested_attributes_with_callbacks_test.rb:132: nested assignment into a loaded or unloaded `birds_with_add` target: the rows assert `loaded?`, the callback log against `@pirate.birds_with_add.to_a - @birds` and the target's records after the assignment; nested attributes here are one graph save with no target to compare.
    if gap("association-target-memory") {
        return;
    }
    unreachable!("known gap: association-target-memory");
}
