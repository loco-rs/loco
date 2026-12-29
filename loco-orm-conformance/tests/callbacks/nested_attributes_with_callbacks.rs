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
    let graph = Graph::of(pirate).nested(AuPirate::birds_with_add, params);
    // `birds_with_add.to_a - @birds`: the records of the target that are none of the two.
    let targets = graph.targets(AuPirate::birds_with_add);
    let old: Vec<_> = birds.iter().map(|bird| Some(bird.id.to_string())).collect();
    let new_birds = targets
        .iter()
        .filter(|t| !old.contains(&t.key_text()))
        .count();
    check("L107", &vec![0; new_birds]);
    drop(targets);
    graph.save().on(tx).await.unwrap();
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

/// The target of `birds_with_add` with the stored birds loaded and `params` assigned onto them.
macro_rules! loaded {
    ($tx:expr, $graph:expr) => {
        $graph
            .load_target(AuPirate::birds_with_add)
            .on($tx)
            .await
            .unwrap()
    };
}

/// `assert_callbacks_not_called` (L107, L108) over the loaded association.
async fn callbacks_not_called_loaded(
    tx: &Transaction<'_>,
    pirate: &AuPirate,
    birds: &[AuBird],
    params: String,
) {
    let params: Vec<AuBirdParams> = serde_json::from_str(&params).unwrap();
    let graph = Graph::of(pirate).nested(AuPirate::birds_with_add, params);
    let target = loaded!(tx, graph);
    // `birds_with_add.to_a - @birds`: the records built, and any stored one that is not of the two.
    let stored = target.stored.iter().map(|(bird, _)| bird.id);
    let others = stored.filter(|id| !birds.iter().any(|old| old.id == *id));
    let new_birds = others.count() + target.built.len() + target.held;
    check("L107", &vec![0; new_birds]);
    drop(target);
    graph.save().on(tx).await.unwrap();
    check("L108", &take_ship_log());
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
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let (pirate, _birds) = pirate_with_two_birds(&tx).await;
    let params: Vec<AuBirdParams> = serde_json::from_str(r#"[{"name": "New Bird"}]"#).unwrap();
    let graph = Graph::of(&pirate).nested(AuPirate::birds_with_add, params);
    let target = loaded!(&tx, graph);
    check("L78", &(target.len() - target.stored.len()));
    let built: Vec<_> = target
        .built
        .iter()
        .map(|bird| bird.get(AuBird::name))
        .collect();
    drop(target);
    graph.save().on(&tx).await.unwrap();
    // As many as the callback saw.
    let seen = built.into_iter().take(take_ship_log().len());
    let new_birds: Vec<_> = seen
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
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let (pirate, birds) = pirate_with_two_birds(&tx).await;
    callbacks_not_called_loaded(&tx, &pirate, &birds, identical_params(&birds)).await;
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
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let (pirate, birds) = pirate_with_two_birds(&tx).await;
    callbacks_not_called_loaded(&tx, &pirate, &birds, destroy_params(&birds)).await;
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
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let (pirate, birds) = pirate_with_two_birds(&tx).await;
    let graph = Graph::of(&pirate).nested(AuPirate::birds_with_add, load_params(&birds));
    let target = loaded!(&tx, graph);
    // The assignment changed the loaded bird itself.
    let (bird, _) = target
        .stored
        .iter()
        .find(|(bird, _)| bird.id == birds[0].id)
        .unwrap();
    check("L141", &(bird.name != birds[0].name));
    let (_, marked) = target
        .stored
        .iter()
        .find(|(bird, _)| bird.id == birds[1].id)
        .unwrap();
    check("L143", marked);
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
    // The assignment is made to a graph, which does not read the collection loaded here: that the callback
    // finds it loaded is the known gap.
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let (pirate, birds) = pirate_with_two_birds(&tx).await;
    // The callback's `birds_with_add_load.to_a` finds the target loaded and sends nothing.
    let mut target = pirate.assoc(AuPirate::birds_with_add_load).collection();
    target.load().on(&tx).await.unwrap();
    assignment_affects_records_load(&pirate, &birds);
    let _ = known_gap(OracleDialect::current(), "nested-attributes-loaded-target");
}
