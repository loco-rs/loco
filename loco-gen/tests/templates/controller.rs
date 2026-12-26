use super::utils::ROUTES_RS;
use insta::assert_snapshot;
use loco_gen::RRgen;
use loco_gen::{collect_messages, generate, AppInfo, Component};
use std::fs;

#[test]
fn can_generate() {
    let component = Component::Controller {
        name: "movie".to_string(),
        actions: vec!["GET".to_string(), "POST".to_string()],
        auth: false,
    };

    let mut settings = insta::Settings::clone_current();
    settings.set_prepend_module_to_snapshot(false);
    settings.set_snapshot_suffix("Api_controller");
    let _guard = settings.bind_to_scope();

    let tree_fs = tree_fs::TreeBuilder::default()
        .drop(true)
        .add_empty("src/controllers/mod.rs")
        .add_empty("tests/requests/mod.rs")
        .add("src/routes.rs", ROUTES_RS)
        .create()
        .unwrap();

    let rrgen = RRgen::with_working_dir(&tree_fs.root);

    let gen_result = generate(
        &rrgen,
        component,
        &AppInfo {
            app_name: "tester".to_string(),
            working_dir: tree_fs.root.clone(),
        },
    )
    .expect("Generation failed");

    assert_snapshot!("generate_results", collect_messages(&gen_result));

    let controllers_path = tree_fs.root.join("src").join("controllers");
    assert_snapshot!(
        "generate[controller_file]",
        fs::read_to_string(controllers_path.join("movie.rs")).expect("controller file missing")
    );
    assert_snapshot!(
        "inject[controller_mod_rs]",
        fs::read_to_string(controllers_path.join("mod.rs")).expect("mod.rs injection failed")
    );
    assert_snapshot!(
        "inject[routes_rs]",
        fs::read_to_string(tree_fs.root.join("src").join("routes.rs"))
            .expect("routes.rs injection failed")
    );

    let test_controllers_path = tree_fs.root.join("tests").join("requests");
    assert_snapshot!(
        "generate[tests_controller_mod_rs]",
        fs::read_to_string(test_controllers_path.join("movie.rs")).expect("test file missing")
    );
    assert_snapshot!(
        "inject[tests_controller_mod_rs]",
        fs::read_to_string(test_controllers_path.join("mod.rs")).expect("test mod.rs missing")
    );
}

/// In an app with authentication a generated controller's routes need a
/// signed-in user, and its request test says so. `--no-auth` opens them.
#[test]
fn a_controller_is_behind_the_apps_sign_in() {
    let generate_in = |signed_in: bool, auth: bool| {
        let mut tree = tree_fs::TreeBuilder::default()
            .drop(true)
            .add_empty("src/controllers/mod.rs")
            .add_empty("tests/requests/mod.rs")
            .add("src/routes.rs", ROUTES_RS);
        if signed_in {
            tree = tree
                .add_empty("src/models/user.rs")
                .add_empty("src/models/session.rs");
        }
        let tree = tree.create().unwrap();
        generate(
            &RRgen::with_working_dir(&tree.root),
            Component::Controller {
                name: "movie".to_string(),
                actions: vec!["list".to_string()],
                auth,
            },
            &AppInfo {
                app_name: "tester".to_string(),
                working_dir: tree.root.clone(),
            },
        )
        .expect("Generation failed");
        let read = |path: &str| fs::read_to_string(tree.root.join(path)).unwrap();
        (read("src/routes.rs"), read("tests/requests/movie.rs"))
    };

    // `index` plus the one requested action.
    let (routes, test) = generate_in(true, true);
    assert!(!routes.contains("allow_unauthenticated"), "{routes}");
    assert_eq!(
        test.matches("assert_status_unauthorized").count(),
        2,
        "{test}"
    );
    assert!(!test.contains("assert_status_ok"), "{test}");

    let (routes, test) = generate_in(true, false);
    assert!(routes.contains("allow_unauthenticated"), "{routes}");
    assert_eq!(test.matches("assert_status_ok").count(), 2, "{test}");

    // Nothing to sign in to: the routes are public either way.
    let (routes, test) = generate_in(false, true);
    assert!(!routes.contains("allow_unauthenticated"), "{routes}");
    assert_eq!(test.matches("assert_status_ok").count(), 2, "{test}");
}

/// Actions are wired to the verb their name implies.
///
/// Every action used to be `get(..)`, so a generated `create` answered GET and
/// nothing else. The generated test asserted that same shape, which is why no
/// gate ever went red: the coverage encoded the defect.
#[test]
fn actions_are_wired_to_the_verb_their_name_implies() {
    let component = Component::Controller {
        name: "movie".to_string(),
        actions: [
            "index", "show", "create", "update", "delete", "destroy", "publish",
        ]
        .iter()
        .map(ToString::to_string)
        .collect(),
        auth: false,
    };

    let tree_fs = tree_fs::TreeBuilder::default()
        .drop(true)
        .add_empty("src/controllers/mod.rs")
        .add_empty("tests/requests/mod.rs")
        .add("src/routes.rs", ROUTES_RS)
        .create()
        .unwrap();

    let rrgen = RRgen::with_working_dir(&tree_fs.root);
    generate(
        &rrgen,
        component,
        &AppInfo {
            app_name: "tester".to_string(),
            working_dir: tree_fs.root.clone(),
        },
    )
    .expect("Generation failed");

    let controller = fs::read_to_string(tree_fs.root.join("src/controllers/movie.rs"))
        .expect("controller file missing");
    let routes = fs::read_to_string(tree_fs.root.join("src/routes.rs")).expect("routes file");

    for (action, verb, path) in [
        ("show", "get", "/{id}"),
        ("create", "post", "/"),
        ("update", "put", "/{id}"),
        ("delete", "delete", "/{id}"),
        ("destroy", "delete", "/{id}"),
        // An action we do not recognise stays a read rather than guessing.
        ("publish", "get", "/publish"),
    ] {
        assert!(
            routes.contains(&format!(
                "api.{verb}(\"{path}\", controllers::movie::{action});"
            )),
            "`{action}` should be drawn as `{verb} {path}`:\n{routes}"
        );
    }
    // `index` was requested and is always generated: exactly one handler.
    assert_eq!(
        controller.matches("pub async fn index(").count(),
        1,
        "{controller}"
    );
    assert!(
        routes.contains("routes.scope(\"/api/movies\", |api| {"),
        "{routes}"
    );
    assert!(
        controller.contains("Path(_id): Path<i64>, State(_ctx)"),
        "member actions take the id:\n{controller}"
    );

    // The generated test has to exercise the route as it is actually wired,
    // otherwise it re-encodes whatever the template got wrong.
    let test = fs::read_to_string(tree_fs.root.join("tests/requests/movie.rs"))
        .expect("test file missing");
    for (verb, path) in [
        ("post", "/api/movies"),
        ("get", "/api/movies/1"),
        ("put", "/api/movies/1"),
        ("delete", "/api/movies/1"),
        ("get", "/api/movies/publish"),
    ] {
        assert!(
            test.contains(&format!("request.{verb}(\"{path}\")")),
            "the generated test should `{verb} {path}`:\n{test}"
        );
    }
}

/// The message names every route drawn, so that a `publish` drawn as a GET is
/// seen at once, and says where to change it.
#[test]
fn the_message_names_the_routes() {
    let tree = tree_fs::TreeBuilder::default()
        .drop(true)
        .add_empty("src/controllers/mod.rs")
        .add_empty("tests/requests/mod.rs")
        .add("src/routes.rs", ROUTES_RS)
        .create()
        .unwrap();
    let result = generate(
        &RRgen::with_working_dir(&tree.root),
        Component::Controller {
            name: "post".to_string(),
            actions: ["create", "show", "publish"]
                .map(ToString::to_string)
                .to_vec(),
            auth: true,
        },
        &AppInfo {
            app_name: "tester".to_string(),
            working_dir: tree.root.clone(),
        },
    )
    .unwrap();
    let messages = collect_messages(&result);
    assert!(
        messages.contains(
            "It answers GET /api/posts, POST /api/posts, GET /api/posts/{id}, \
             GET /api/posts/publish. Change a verb or a path in `src/routes.rs`."
        ),
        "{messages}"
    );
}
