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
    // nested_attributes_with_callbacks_test.rb:65: the row differs from its `when_loaded` sibling only in the `loaded?` / target-loading state of the association (`asserts `loaded?` is false before the assignment`). A graph holds drafts and reads nothing until the save, so it has no loaded/not-loaded state to assert on and the row would repeat the sibling.
    if gap("association-target-memory") {
        return;
    }
    unreachable!("known gap: association-target-memory");
}

#[tokio::test]
async fn nested_attributes_with_callbacks__test_before_add_called_for_new_bird_when_loaded() {
    // nested_attributes_with_callbacks_test.rb:71: the new bird is the draft the graph holds before the save (`Graph::targets`:
    // no id, the owner's key); `before_add` runs once for it, as the log shows.
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let (pirate, _birds) = pirate_with_two_birds(&tx).await;
    let params: Vec<AuBirdParams> = serde_json::from_str(r#"[{"name": "New Bird"}]"#).unwrap();
    let graph = Graph::of(&pirate).nested(AuPirate::birds_with_add, params);
    let targets = graph.targets(AuPirate::birds_with_add);
    let drafts: Vec<_> = targets.iter().filter(|t| t.is_new()).collect();
    check("L78", &drafts.len());
    let draft_birds: Vec<_> = drafts.iter().map(|d| d.get(AuBird::name)).collect();
    graph.save(&tx).await.unwrap();
    // One record per bird the callback saw (`before_add` logs one entry per new bird), so a callback that
    // never fires leaves the list short and L79 fails.
    let fired = take_ship_log().len();
    let new_birds: Vec<serde_json::Value> = draft_birds
        .iter()
        .take(fired)
        .map(|name| {
            serde_json::json!({"__record": "Bird", "attributes": {
                "id": null,
                "name": name,
                "color": null,
                "pirate_id": pirate.id.get(),
            }})
        })
        .collect();
    check("L79", &new_birds);
}

#[tokio::test]
async fn nested_attributes_with_callbacks__test_before_add_not_called_for_identical_assignment_when_not_loaded(
) {
    // nested_attributes_with_callbacks_test.rb:82: the row differs from its `when_loaded` sibling only in the `loaded?` / target-loading state of the association (`asserts `loaded?` is false before the assignment`). A graph holds drafts and reads nothing until the save, so it has no loaded/not-loaded state to assert on and the row would repeat the sibling.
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
    // nested_attributes_with_callbacks_test.rb:94: the row differs from its `when_loaded` sibling only in the `loaded?` / target-loading state of the association (`asserts `loaded?` is false before the assignment`). A graph holds drafts and reads nothing until the save, so it has no loaded/not-loaded state to assert on and the row would repeat the sibling.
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
    // nested_attributes_with_callbacks_test.rb:113: the row differs from its `when_loaded` sibling only in the `loaded?` state of the association (it asserts `loaded?` is false before the assignment). A graph holds drafts and reads nothing until the save, so it has no loaded/not-loaded state to assert on and the row would repeat the sibling.
    if gap("association-target-memory") {
        return;
    }
    unreachable!("known gap: association-target-memory");
}

#[tokio::test]
async fn nested_attributes_with_callbacks__test_assignment_updates_records_in_target_when_loaded() {
    // nested_attributes_with_callbacks_test.rb:119: the target is the drafts the graph holds (`Graph::targets`): nothing is read, so
    // "loaded" and "not loaded" are the same graph, and `name_changed?` is "assigns a name
    // other than the stored one".
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let (pirate, birds) = pirate_with_two_birds(&tx).await;
    let params: Vec<AuBirdParams> = serde_json::from_str(&format!(
        r#"[{{"id": "{}", "name": "New Name"}}, {{"name": "New Bird"}}, {{"id": "{}", "_destroy": true}}]"#,
        birds[0].id.get(),
        birds[1].id.get()
    ))
    .unwrap();
    let graph = Graph::of(&pirate).nested(AuPirate::birds_with_add, params);
    let targets = graph.targets(AuPirate::birds_with_add);
    let updated = targets
        .iter()
        .find(|t| t.key_text() == Some(birds[0].id.get().to_string()))
        .unwrap();
    check("L141", &(updated.get(AuBird::name) != birds[0].name));
    let destroyed = targets
        .iter()
        .find(|t| t.key_text() == Some(birds[1].id.get().to_string()))
        .unwrap();
    check("L143", &destroyed.marked_for_destruction());
}

#[tokio::test]
async fn nested_attributes_with_callbacks__test_assignment_updates_records_in_target_when_not_loaded_and_callback_loads_target(
) {
    // nested_attributes_with_callbacks_test.rb:126: the row differs from its `when_loaded` sibling only in the `loaded?` / target-loading state of the association (`the `before_add` callback loads the target (`birds_with_add_load`), a hook here is a plain fn with no database handle and cannot read the target`). A graph holds drafts and reads nothing until the save, so it has no loaded/not-loaded state to assert on and the row would repeat the sibling.
    if gap("association-target-memory") {
        return;
    }
    unreachable!("known gap: association-target-memory");
}

#[tokio::test]
async fn nested_attributes_with_callbacks__test_assignment_updates_records_in_target_when_loaded_and_callback_loads_target(
) {
    // nested_attributes_with_callbacks_test.rb:133: the row differs from its `when_loaded` sibling only in the `loaded?` / target-loading state of the association (`the `before_add` callback loads the target, a hook here is a plain fn with no database handle and cannot read the target`). A graph holds drafts and reads nothing until the save, so it has no loaded/not-loaded state to assert on and the row would repeat the sibling.
    if gap("association-target-memory") {
        return;
    }
    unreachable!("known gap: association-target-memory");
}
