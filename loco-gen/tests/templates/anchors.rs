//! Every app tree that ships in this repository must stay generatable into.
//!
//! Generators wire their output into the app by injecting at anchor comments —
//! `inject-above` in the migrator, `// scaffold:imports` and
//! `// scaffold:routes` in the SPA route table. An anchor that goes missing
//! used to cost nothing at review time and everything at use time: through
//! rrgen 0.5 the injection rewrote the file unchanged and still reported
//! `injected: …`, so the generated code was written, compiled, and never
//! reached.
//!
//! rrgen 0.6 makes that a hard error, which is the right behaviour for a user's
//! own app and the wrong thing to discover in ours: `examples/reference_spa` had
//! lost both scaffold anchors, so `loco g scaffold` inside the repository's own
//! reference SPA would have failed outright.
//!
//! These tests read the files as they ship. Nothing else does.

use std::path::{Path, PathBuf};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("loco-gen sits one level below the repo root")
        .to_path_buf()
}

fn read(relative: &str) -> String {
    let path = repo_root().join(relative);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// Both the template new apps are built from and the example apps users clone.
const MIGRATORS: [&str; 1] = ["loco-new/base_template/src/migrations/mod.rs.t"];

const ROUTE_TABLES: [&str; 2] = [
    "loco-new/base_template/frontend/src/routes.tsx",
    "examples/reference_spa/frontend/src/routes.tsx",
];

/// The scaffold also injects a nav entry, so a generated resource is reachable
/// from somewhere other than the address bar. Same rrgen 0.6 rule applies: lose
/// the anchor and `loco g scaffold` fails outright.
const HOME_PAGES: [&str; 3] = [
    "loco-new/base_template/frontend/src/pages/Home.tsx",
    "loco-new/base_template/frontend_inertia/src/pages/Home.tsx",
    "examples/reference_spa/frontend/src/pages/Home.tsx",
];

#[test]
fn every_migrator_keeps_the_anchor_migrations_are_registered_at() {
    for migrator in MIGRATORS {
        let content = read(migrator);
        assert!(
            content.contains("inject-above"),
            "{migrator} has no `inject-above` comment, so `loco g model` cannot register \
             a migration in it"
        );
    }
}

#[test]
fn new_apps_keep_the_anchor_models_are_listed_at() {
    let app = "loco-new/base_template/src/app.rs.t";
    assert!(
        read(app).contains("// models-inject"),
        "{app} has no `// models-inject` comment, so `loco g model` cannot list a model in \
         `Hooks::models`"
    );
}

#[test]
fn every_route_table_keeps_the_anchors_the_scaffold_injects_at() {
    for route_table in ROUTE_TABLES {
        let content = read(route_table);
        for anchor in ["// scaffold:imports", "// scaffold:routes"] {
            assert!(
                content.contains(anchor),
                "{route_table} has no `{anchor}` comment, so `loco g scaffold` cannot add \
                 a page to it"
            );
        }
    }
}

#[test]
fn every_home_page_keeps_the_anchor_the_scaffold_links_from() {
    for home in HOME_PAGES {
        let content = read(home);
        assert!(
            content.contains("scaffold:nav"),
            "{home} has no `scaffold:nav` comment, so `loco g scaffold` cannot link to \
             the resource it just generated"
        );
    }
}

#[test]
fn every_routes_file_keeps_the_function_routes_are_drawn_in() {
    let routes = "loco-new/base_template/src/routes.rs.t";
    assert!(
        read(routes).contains("pub fn draw("),
        "{routes} has no `fn draw(`, so `loco g scaffold` cannot draw a route in it"
    );
}
