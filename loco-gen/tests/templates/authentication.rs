use super::utils::APP_ROUTS;
use insta::assert_snapshot;
use loco_gen::{generate, AppInfo, Component, RRgen};
use std::fs;

const MIGRATIONS: &str = "loco_rs::orm::migrations!(crate = loco_rs::orm;
    // inject-above (do not remove this comment)
);
";

/// An `auth:` section of the app's own, and a section after it.
const CONFIG: &str = "server:
  port: 5150

auth:
  # JWT authentication
  jwt:
    secret: abc
    expiration: 604800 # 7 days

workers:
  mode: BackgroundAsync
";

const CARGO_TOML: &str = "[package]
name = \"tester\"

[dependencies]
loco-rs = { version = \"1.4\", default-features = false, features = [\"sqlite\"] }
";

fn app(html: bool) -> tree_fs::Tree {
    let mut tree = tree_fs::TreeBuilder::default()
        .drop(true)
        .add("src/lib.rs", "pub mod app;\npub mod controllers;\n")
        .add_empty("src/controllers/mod.rs")
        .add("src/migrations/mod.rs", MIGRATIONS)
        .add("src/app.rs", APP_ROUTS)
        .add("config/development.yaml", CONFIG)
        .add("config/production.yaml", "server:\n  port: 5150\n")
        .add("tests/mod.rs", "mod support;\n")
        .add_empty("tests/models/mod.rs")
        .add("src/dtos/mod.rs", "pub mod common;\n")
        .add("Cargo.toml", CARGO_TOML);
    if html {
        tree = tree.add_empty("src/initializers/view_engine.rs");
    }
    tree.create().unwrap()
}

fn run(tree: &tree_fs::Tree) -> loco_gen::Result<()> {
    generate(
        &RRgen::with_working_dir(&tree.root),
        Component::Authentication {},
        &AppInfo {
            app_name: "tester".to_string(),
            working_dir: tree.root.clone(),
        },
    )
    .map(|_| ())
}

fn read(tree: &tree_fs::Tree, path: &str) -> String {
    fs::read_to_string(tree.root.join(path)).unwrap_or_else(|e| panic!("{path}: {e}"))
}

fn migration(tree: &tree_fs::Tree) -> String {
    let file = fs::read_dir(tree.root.join("src/migrations"))
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .find(|name| name.ends_with("_create_users_and_sessions.rs"))
        .expect("the migration");
    read(tree, &format!("src/migrations/{file}"))
}

#[test]
fn writes_the_files_and_wires_them() {
    let mut settings = insta::Settings::clone_current();
    settings.set_prepend_module_to_snapshot(false);
    settings.set_snapshot_suffix("authentication");
    let _guard = settings.bind_to_scope();

    for (kind, html) in [("html", true), ("api", false)] {
        let tree = app(html);
        run(&tree).unwrap();
        for file in [
            "src/controllers/sessions.rs",
            "src/controllers/passwords.rs",
            "tests/requests/sessions.rs",
            "tests/requests/passwords.rs",
        ] {
            assert_snapshot!(
                format!("generate[{kind}_{}]", file.replace(['/', '.'], "_")),
                read(&tree, file)
            );
        }
        assert_snapshot!(format!("inject[{kind}_app_rs]"), read(&tree, "src/app.rs"));
        for env in ["development", "production"] {
            assert_snapshot!(
                format!("inject[{kind}_{env}_yaml]"),
                read(&tree, &format!("config/{env}.yaml"))
            );
        }
        if html {
            assert_snapshot!("generate[migration]", migration(&tree));
            assert_snapshot!("generate[user]", read(&tree, "src/models/user.rs"));
            assert_snapshot!("generate[session]", read(&tree, "src/models/session.rs"));
            assert_snapshot!("inject[cargo_toml]", read(&tree, "Cargo.toml"));
            assert_snapshot!("inject[lib_rs]", read(&tree, "src/lib.rs"));
        }
        assert_eq!(
            tree.root.join("assets/views/sessions/new.html").exists(),
            html
        );
        assert!(read(&tree, "tests/mod.rs").contains("mod requests;"));
    }
}

#[test]
fn an_app_with_a_routes_file_gets_resource_lines() {
    let mut settings = insta::Settings::clone_current();
    settings.set_prepend_module_to_snapshot(false);
    settings.set_snapshot_suffix("authentication");
    let _guard = settings.bind_to_scope();

    for html in [true, false] {
        let tree = app(html);
        fs::write(
            tree.root.join("src/routes.rs"),
            "pub fn draw(routes: &mut RouteSet) {\n}\n",
        )
        .unwrap();
        run(&tree).unwrap();

        let routes = read(&tree, "src/routes.rs");
        let kind = if html { "html" } else { "api" };
        assert_snapshot!(format!("inject[{kind}_routes_rs]"), routes);
        assert!(!read(&tree, "src/app.rs").contains("sessions::routes"));
        assert!(!read(&tree, "src/controllers/sessions.rs").contains("fn routes()"));
    }
}

#[test]
fn an_app_that_has_users_is_left_alone() {
    for taken in ["user", "users", "session"] {
        let tree = app(true);
        fs::create_dir_all(tree.root.join("src/models")).unwrap();
        fs::write(
            tree.root.join(format!("src/models/{taken}.rs")),
            "// mine\n",
        )
        .unwrap();

        let err = run(&tree).unwrap_err().to_string();
        assert!(err.contains(&format!("src/models/{taken}.rs")), "{err}");
        assert_eq!(read(&tree, "config/development.yaml"), CONFIG);
        assert_eq!(read(&tree, "src/app.rs"), APP_ROUTS);
        assert!(!tree.root.join("src/controllers/sessions.rs").exists());
    }
}

#[test]
fn other_generators_follow_the_app_sign_in() {
    let tree = app(false);
    run(&tree).unwrap();
    let generate = |component| {
        generate(
            &RRgen::with_working_dir(&tree.root),
            component,
            &AppInfo {
                app_name: "tester".to_string(),
                working_dir: tree.root.clone(),
            },
        )
        .unwrap()
    };
    let scaffold = |name: &str, fields: &[(&str, &str)], auth| Component::Scaffold {
        name: name.to_string(),
        with_tz: true,
        fields: fields
            .iter()
            .map(|(n, t)| ((*n).to_string(), (*t).to_string()))
            .collect(),
        frontend: false,
        auth,
    };
    generate(scaffold("note", &[("user", "references")], true));
    generate(scaffold("tag", &[("name", "string")], false));

    let notes = read(&tree, "src/controllers/notes.rs");
    assert!(notes.contains("CurrentUser(user): CurrentUser<User>"));
    assert!(notes.contains("models::user::User"), "{notes}");
    assert!(!notes.contains("JWT"), "{notes}");
    assert!(read(&tree, "src/models/notes.rs").contains("use super::user::User;"));

    let app_rs = read(&tree, "src/app.rs");
    assert!(app_rs.contains("            .add_route(controllers::notes::routes())"));
    assert!(app_rs.contains(
        ".allow_unauthenticated(|routes| routes.add_route(controllers::tags::routes()))"
    ));
}
