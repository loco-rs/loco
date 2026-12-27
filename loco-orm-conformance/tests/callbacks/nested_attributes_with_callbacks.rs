//! `nested_attributes_with_callbacks_test.rb`.
#![allow(non_snake_case)]
use loco_orm_conformance::ar::au::*;
use loco_orm_conformance::oracle::Dialect as OracleDialect;
use loco_orm_conformance::prelude::*;

/// `setup`: a saved pirate with `Bird1` and `Bird2`; the callback log starts empty.
async fn pirate_with_two_birds(tx: &Transaction<'_>) -> (AuPirate, Vec<AuBird>) {
    let pirate = AuPirate::new()
        .set(AuPirate::catchphrase, "Don't call me!")
        .create()
        .on(tx)
        .await
        .unwrap();
    let mut birds = Vec::new();
    for name in ["Bird1", "Bird2"] {
        birds.push(
            AuBird::new()
                .set(AuBird::name, name)
                .set(AuBird::pirate_id, pirate.id)
                .create()
                .on(tx)
                .await
                .unwrap(),
        );
    }
    take_ship_log();
    (pirate, birds)
}

/// `assert_new_bird_with_callback_called` (L78, L79) after `birds_with_add_attributes = [{name: "New Bird"}]`.
async fn new_bird_with_callback_called(tx: &Transaction<'_>, pirate: &AuPirate) {
    let params: Vec<AuBirdParams> = serde_json::from_str(r#"[{"name": "New Bird"}]"#).unwrap();
    let graph = Graph::of(pirate).nested(AuPirate::birds_with_add, params);
    let targets = graph.targets(AuPirate::birds_with_add);
    let drafts: Vec<_> = targets.iter().filter(|t| t.new_record()).collect();
    check("L78", &drafts.len());
    let draft_birds: Vec<_> = drafts.iter().map(|d| d.get(AuBird::name)).collect();
    graph.save().on(tx).await.unwrap();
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

/// `assert_callbacks_not_called` (L107, L108) after assigning `params`: the birds that were not
/// there before, and the callback log.
async fn callbacks_not_called(
    tx: &Transaction<'_>,
    pirate: &AuPirate,
    birds: &[AuBird],
    params: String,
) {
    let params: Vec<AuBirdParams> = serde_json::from_str(&params).unwrap();
    Graph::of(pirate)
        .nested(AuPirate::birds_with_add, params)
        .save()
        .on(tx)
        .await
        .unwrap();
    let after = AuBird::filter(AuBird::pirate_id.eq(pirate.id))
        .order(AuBird::id)
        .all()
        .on(tx)
        .await
        .unwrap();
    let new_birds: Vec<_> = after
        .iter()
        .filter(|b| !birds.iter().any(|old| old.id == b.id))
        .collect();
    check("L107", &new_birds);
    check("L108", &take_ship_log());
}

fn identical_params(birds: &[AuBird]) -> String {
    format!(
        r#"[{{"id": {}, "name": "Bird1"}}, {{"id": {}, "name": "Bird2"}}]"#,
        birds[0].id.get(),
        birds[1].id.get()
    )
}

fn destroy_params(birds: &[AuBird]) -> String {
    format!(r#"[{{"id": {}, "_destroy": true}}]"#, birds[1].id.get())
}

/// `assert_assignment_affects_records_in_target` (L141, L143) after the update / new / destroy assignment.
fn assignment_affects_records(pirate: &AuPirate, birds: &[AuBird]) {
    let params: Vec<AuBirdParams> = serde_json::from_str(&format!(
        r#"[{{"id": "{}", "name": "New Name"}}, {{"name": "New Bird"}}, {{"id": "{}", "_destroy": true}}]"#,
        birds[0].id.get(),
        birds[1].id.get()
    ))
    .unwrap();
    let graph = Graph::of(pirate).nested(AuPirate::birds_with_add, params);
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

fn load_params(birds: &[AuBird]) -> Vec<AuBirdParams> {
    serde_json::from_str(&format!(
        r#"[{{"id": "{}", "name": "New Name"}}, {{"name": "New Bird"}}, {{"id": "{}", "_destroy": true}}]"#,
        birds[0].id.get(),
        birds[1].id.get()
    ))
    .unwrap()
}

/// `assert_assignment_affects_records_in_target` (L141, L143) after the update / new / destroy assignment.
fn assignment_affects_records_load(pirate: &AuPirate, birds: &[AuBird]) {
    let params = load_params(birds);
    let graph = Graph::of(pirate).nested(AuPirate::birds_with_add_load, params);
    let targets = graph.targets(AuPirate::birds_with_add_load);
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
async fn nested_attributes_with_callbacks__test_before_add_called_for_new_bird_when_not_loaded() {
    // nested_attributes_with_callbacks_test.rb:65: a collection never loads itself, so `loaded?` is
    // false before the assignment (L66, D115 `Loaded::loaded`) and the nested assignment runs
    // on the unloaded association; the outcome is the sibling's (L78, L79).
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let (pirate, _birds) = pirate_with_two_birds(&tx).await;
    let birds = pirate.assoc(AuPirate::birds_with_add);
    check("L66", &!birds.collection().loaded());
    new_bird_with_callback_called(&tx, &pirate).await;
}

#[tokio::test]
async fn nested_attributes_with_callbacks__test_before_add_called_for_new_bird_when_loaded() {
    // nested_attributes_with_callbacks_test.rb:71: the new bird is the draft the graph holds before the save (`Graph::targets`:
    // no id, the owner's key); `before_add` runs once for it, as the log shows.
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let (pirate, _birds) = pirate_with_two_birds(&tx).await;
    new_bird_with_callback_called(&tx, &pirate).await;
}

#[tokio::test]
async fn nested_attributes_with_callbacks__test_before_add_not_called_for_identical_assignment_when_not_loaded(
) {
    // nested_attributes_with_callbacks_test.rb:82: `loaded?` is false before the assignment (L83),
    // then the sibling's outcome (L107, L108).
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let (pirate, birds) = pirate_with_two_birds(&tx).await;
    let proxy = pirate.assoc(AuPirate::birds_with_add);
    check("L83", &!proxy.collection().loaded());
    callbacks_not_called(&tx, &pirate, &birds, identical_params(&birds)).await;
}

#[tokio::test]
async fn nested_attributes_with_callbacks__test_before_add_not_called_for_identical_assignment_when_loaded(
) {
    // nested_attributes_with_callbacks_test.rb:88: the target is stored rows here, so
    // `@pirate.birds_with_add.to_a - @birds` is the birds that were not there before.
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let (pirate, birds) = pirate_with_two_birds(&tx).await;
    callbacks_not_called(&tx, &pirate, &birds, identical_params(&birds)).await;
}

#[tokio::test]
async fn nested_attributes_with_callbacks__test_before_add_not_called_for_destroy_assignment_when_not_loaded(
) {
    // nested_attributes_with_callbacks_test.rb:94: `loaded?` is false before the assignment (L95),
    // then the sibling's outcome (L107, L108).
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let (pirate, birds) = pirate_with_two_birds(&tx).await;
    let proxy = pirate.assoc(AuPirate::birds_with_add);
    check("L95", &!proxy.collection().loaded());
    callbacks_not_called(&tx, &pirate, &birds, destroy_params(&birds)).await;
}

#[tokio::test]
async fn nested_attributes_with_callbacks__test_before_add_not_called_for_deletion_assignment_when_loaded(
) {
    // nested_attributes_with_callbacks_test.rb:100: the target is stored rows here, so
    // `@pirate.birds_with_add.to_a - @birds` is the birds that were not there before.
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let (pirate, birds) = pirate_with_two_birds(&tx).await;
    callbacks_not_called(&tx, &pirate, &birds, destroy_params(&birds)).await;
}

#[tokio::test]
async fn nested_attributes_with_callbacks__test_assignment_updates_records_in_target_when_not_loaded(
) {
    // nested_attributes_with_callbacks_test.rb:113: `loaded?` is false before the assignment (L114),
    // then the sibling's outcome (L141, L143).
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let (pirate, birds) = pirate_with_two_birds(&tx).await;
    let proxy = pirate.assoc(AuPirate::birds_with_add);
    check("L114", &!proxy.collection().loaded());
    assignment_affects_records(&pirate, &birds);
}

#[tokio::test]
async fn nested_attributes_with_callbacks__test_assignment_updates_records_in_target_when_loaded() {
    // nested_attributes_with_callbacks_test.rb:119: the target is the drafts the graph holds (`Graph::targets`): nothing is read, so
    // "loaded" and "not loaded" are the same graph, and `name_changed?` is "assigns a name
    // other than the stored one".
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let (pirate, birds) = pirate_with_two_birds(&tx).await;
    assignment_affects_records(&pirate, &birds);
}

#[tokio::test]
async fn nested_attributes_with_callbacks__test_assignment_updates_records_in_target_when_not_loaded_and_callback_loads_target(
) {
    // `before_add_in` gets the database and loads the target. It runs when the graph is saved, where Rails
    // runs it at the assignment.
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let (pirate, birds) = pirate_with_two_birds(&tx).await;
    let proxy = pirate.assoc(AuPirate::birds_with_add_load);
    check("L127", &!proxy.collection().loaded());
    assignment_affects_records_load(&pirate, &birds);
    let ((), mut sql) = capture(async {
        Graph::of(&pirate)
            .nested(AuPirate::birds_with_add_load, load_params(&birds))
            .save()
            .on(&tx)
            .await
            .unwrap();
    })
    .await;
    // The load is the one read of the save that names no key.
    let load = sql
        .statements
        .iter()
        .position(|s| s.starts_with("SELECT") && !s.contains(r#""id" IN"#))
        .expect("the callback read the birds");
    let sql = Sql {
        statements: vec![sql.statements.swap_remove(load)],
        binds: vec![sql.binds.swap_remove(load)],
    };
    check_sql_tail("L141#0", &sql);
}

#[tokio::test]
async fn nested_attributes_with_callbacks__test_assignment_updates_records_in_target_when_loaded_and_callback_loads_target(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let (pirate, birds) = pirate_with_two_birds(&tx).await;
    // The callback's `birds_with_add_load.to_a` finds the target loaded and sends nothing.
    let mut target = pirate.assoc(AuPirate::birds_with_add_load).collection();
    target.load().on(&tx).await.unwrap();
    assignment_affects_records_load(&pirate, &birds);
}
