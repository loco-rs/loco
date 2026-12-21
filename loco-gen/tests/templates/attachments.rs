use super::utils::MIGRATION_SRC_LIB;
use loco_gen::{generate, AppInfo, Component, RRgen};
use std::fs;

const APP: &str = "fn routes() -> AppRoutes {\n        AppRoutes::with_default_routes()\n    }\n";

#[test]
fn writes_the_migration_and_mounts_the_route_once() {
    let tree_fs = tree_fs::TreeBuilder::default()
        .drop(true)
        .add("src/migrations/mod.rs", MIGRATION_SRC_LIB)
        .add("src/app.rs", APP)
        .create()
        .unwrap();
    let rrgen = RRgen::with_working_dir(&tree_fs.root);
    let app = AppInfo {
        app_name: "tester".to_string(),
        working_dir: tree_fs.root.clone(),
    };
    let run = || generate(&rrgen, Component::Attachments {}, &app).expect("generate");
    run();
    run();

    let migrations: Vec<_> = fs::read_dir(tree_fs.root.join("src/migrations"))
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.ends_with("_create_loco_attachments.rs"))
        .collect();
    assert_eq!(migrations.len(), 1, "{migrations:?}");
    let list = fs::read_to_string(tree_fs.root.join("src/migrations/mod.rs")).unwrap();
    assert!(list.contains("_create_loco_attachments,"), "{list}");
    let source = fs::read_to_string(tree_fs.root.join("src/app.rs")).unwrap();
    assert_eq!(
        source.matches("attachments::routes()").count(),
        1,
        "{source}"
    );
}
