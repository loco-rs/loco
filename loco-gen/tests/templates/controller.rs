use super::utils::ROUTES_RS;
use insta::assert_snapshot;
use loco_gen::RRgen;
use loco_gen::{collect_messages, destroy, generate, AppInfo, Component};
use std::{fs, path::Path};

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

    let (routes, test) = generate_in(true, true);
    assert!(!routes.contains("allow_unauthenticated"), "{routes}");
    assert_eq!(
        test.matches("assert_status_unauthorized").count(),
        1,
        "{test}"
    );
    assert!(!test.contains("assert_status_ok"), "{test}");

    let (routes, test) = generate_in(true, false);
    assert!(routes.contains("allow_unauthenticated"), "{routes}");
    assert_eq!(test.matches("assert_status_ok").count(), 1, "{test}");

    // Nothing to sign in to: the routes are public either way.
    let (routes, test) = generate_in(false, true);
    assert!(!routes.contains("allow_unauthenticated"), "{routes}");
    assert_eq!(test.matches("assert_status_ok").count(), 1, "{test}");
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
            "It answers POST /api/posts, GET /api/posts/{id}, GET /api/posts/publish. Change a verb or a path in `src/routes.rs`."
        ),
        "{messages}"
    );
}

const WITH_PAGES: (&str, &str) = ("src/initializers/view_engine.rs", "");

/// An app with `files`, besides those every app has.
fn app_with(files: &[(&str, &str)]) -> tree_fs::Tree {
    let mut tree = tree_fs::TreeBuilder::default()
        .drop(true)
        .add("src/controllers/mod.rs", "pub mod home;\n")
        .add("tests/mod.rs", "mod requests;\n")
        .add("tests/requests/mod.rs", "mod home;\n")
        .add("src/routes.rs", ROUTES_RS);
    for (file, content) in files {
        tree = tree.add(file, content);
    }
    tree.create().unwrap()
}

fn controller(
    root: &Path,
    name: &str,
    actions: &[&str],
    auth: bool,
) -> loco_gen::Result<loco_gen::GenerateResults> {
    generate(
        &RRgen::with_working_dir(root),
        Component::Controller {
            name: name.to_string(),
            actions: actions.iter().map(ToString::to_string).collect(),
            auth,
        },
        &AppInfo {
            app_name: "tester".to_string(),
            working_dir: root.to_path_buf(),
        },
    )
}

fn read(root: &Path, file: &str) -> String {
    fs::read_to_string(root.join(file)).unwrap_or_else(|_| panic!("no {file}"))
}

/// Rails: `g controller Pages about` answers `GET /pages/about` with a page.
#[test]
fn an_app_with_pages_gets_a_page_for_each_action() {
    let tree = app_with(&[WITH_PAGES]);
    let results = controller(&tree.root, "Pages", &["about", "create", "edit"], true).unwrap();
    assert!(
        collect_messages(&results)
            .contains("It answers GET /pages/about, POST /pages, GET /pages/{id}/edit."),
        "{}",
        collect_messages(&results)
    );
    let routes = read(&tree.root, "src/routes.rs");
    for line in [
        r#"    routes.get("/pages/about", controllers::pages::about);"#,
        r#"    routes.post("/pages", controllers::pages::create);"#,
        r#"    routes.get("/pages/{id}/edit", controllers::pages::edit);"#,
    ] {
        assert!(routes.contains(line), "{line}\n{routes}");
    }
    let source = read(&tree.root, "src/controllers/pages.rs");
    assert!(!source.contains("fn index"), "{source}");
    assert!(
        source.contains(r#"format::view(&v, "pages/about.html", data!({}))"#),
        "{source}"
    );
    let page = read(&tree.root, "assets/views/pages/about.html");
    assert!(page.contains("<h1>Pages#about</h1>"), "{page}");
    assert!(page.contains("Find me in assets/views/pages/about.html"));
    assert!(tree.root.join("assets/views/pages/edit.html").exists());
    assert!(!tree.root.join("assets/views/pages/create.html").exists());
    let test = read(&tree.root, "tests/requests/pages.rs");
    assert!(
        test.contains(r#"app.request.get("/pages/about")"#),
        "{test}"
    );
    assert!(test.contains(r#"contains("Pages#about")"#), "{test}");
}

#[test]
fn an_inertia_app_gets_a_component_for_each_action() {
    let tree = app_with(&[(
        "frontend/package.json",
        r#"{"dependencies":{"@inertiajs/react":"3"}}"#,
    )]);
    controller(&tree.root, "pages", &["about_us"], true).unwrap();
    let source = read(&tree.root, "src/controllers/pages.rs");
    assert!(
        source.contains(r#"inertia.render("pages/AboutUs", data!({}))"#),
        "{source}"
    );
    let page = read(&tree.root, "frontend/src/pages/pages/AboutUs.tsx");
    assert!(page.contains("function AboutUsPage()"), "{page}");
    let routes = read(&tree.root, "src/routes.rs");
    assert!(
        routes.contains(r#"routes.get("/pages/about_us", controllers::pages::about_us);"#),
        "{routes}"
    );
}

/// Behind a sign-in the test sees the page as the fixture user does.
#[test]
fn a_page_behind_a_sign_in_is_tested_signed_in() {
    let signed_in = [
        WITH_PAGES,
        ("src/models/user.rs", ""),
        ("src/models/session.rs", ""),
        ("tests/requests/prepare_data.rs", ""),
    ];
    let tree = app_with(&signed_in);
    controller(&tree.root, "admin/pages", &["about"], true).unwrap();
    let test = read(&tree.root, "tests/requests/admin/pages.rs");
    assert!(test.contains("use super::super::prepare_data;"), "{test}");
    assert!(test.contains("assert_status_unauthorized"), "{test}");
    assert!(test.contains("sign_in_ann(&mut app)"), "{test}");

    let tree = app_with(&signed_in);
    controller(&tree.root, "admin/pages", &["about"], false).unwrap();
    let routes = read(&tree.root, "src/routes.rs");
    let drawn = r#"    routes.allow_unauthenticated(|routes| {
        routes.namespace("admin", |admin| {
            admin.get("/pages/about", controllers::admin::pages::about);
        });
    });
"#;
    assert!(routes.contains(drawn), "{routes}");
}

/// Rails' `class Admin::PostsController`, in `namespace :admin`.
#[test]
fn a_namespace_is_a_folder() {
    let html = r#"    routes.namespace("admin", |admin| {
        admin.get("/posts", controllers::admin::posts::index);
    });
"#;
    let json = r#"    routes.scope("/api", |api| {
        api.namespace("admin", |admin| {
            admin.get("/posts", controllers::admin::posts::index);
        });
    });
"#;
    for (files, name, drawn, path) in [
        (&[WITH_PAGES][..], "admin/posts", html, "/admin/posts"),
        (&[], "Admin::Posts", json, "/api/admin/posts"),
    ] {
        let tree = app_with(files);
        controller(&tree.root, name, &["index"], true).unwrap();
        let routes = read(&tree.root, "src/routes.rs");
        assert!(routes.contains(drawn), "{routes}");
        assert_eq!(
            read(&tree.root, "src/controllers/mod.rs"),
            "pub mod home;\npub mod admin;\n"
        );
        for list in [
            "src/controllers/admin/mod.rs",
            "tests/requests/admin/mod.rs",
        ] {
            assert_eq!(read(&tree.root, list).trim(), "pub mod posts;", "{list}");
        }
        assert!(read(&tree.root, "src/controllers/admin/posts.rs").contains("fn index"));
        assert!(read(&tree.root, "tests/requests/admin/posts.rs")
            .contains(&format!("request.get(\"{path}\")")));
    }
}

#[test]
fn a_controller_without_actions_is_empty() {
    let tree = app_with(&[]);
    let results = controller(&tree.root, "posts", &[], true).unwrap();
    assert!(collect_messages(&results).contains("It has no actions"));
    assert_eq!(read(&tree.root, "src/routes.rs"), ROUTES_RS);
    let source = read(&tree.root, "src/controllers/posts.rs");
    assert!(
        source.lines().all(|line| line.starts_with("//!")),
        "{source}"
    );
    let test = read(&tree.root, "tests/requests/posts.rs");
    assert_eq!(test, "//! No action to test yet.\n");
}

#[test]
fn a_namespace_that_cannot_work_is_refused() {
    let tree = app_with(&[("src/controllers/shop/mod.rs", ""), WITH_PAGES]);
    controller(&tree.root, "pages", &["about"], true).unwrap();
    for (name, why) in [
        ("admin/admin", "its folder is called that"),
        ("type/posts", "a word of Rust"),
        ("admin/", "write the folders before it"),
        ("shop", "is a namespace"),
    ] {
        let err = controller(&tree.root, name, &["index"], true)
            .expect_err(name)
            .to_string();
        assert!(err.contains(why), "{name}: {err}");
    }
    // The route is there, the file is not.
    fs::remove_file(tree.root.join("src/controllers/pages.rs")).unwrap();
    let err = controller(&tree.root, "pages", &["about"], true)
        .unwrap_err()
        .to_string();
    assert!(err.contains("already draws `/pages/about`"), "{err}");
}

/// Each run is undone on its own, and the folders go with the last one.
#[test]
fn a_namespace_goes_with_its_last_controller() {
    fn files(root: &Path) -> std::collections::BTreeMap<String, String> {
        let pattern = format!("{}/**/*.*", root.display());
        glob::glob(&pattern)
            .unwrap()
            .flatten()
            .filter(|path| path.is_file())
            .map(|path| {
                let name = path.strip_prefix(root).unwrap().display().to_string();
                (name, fs::read_to_string(&path).unwrap())
            })
            .collect()
    }
    let names = [
        "admin/posts",
        "admin/users",
        "admin/reports/daily",
        "admin/reports/weekly",
    ];
    for order in [[0, 1, 2, 3], [3, 2, 1, 0], [2, 0, 3, 1]] {
        let tree = app_with(&[WITH_PAGES]);
        let before = files(&tree.root);
        for name in names {
            let snapshot = destroy::Snapshot::take(&tree.root).unwrap();
            controller(&tree.root, name, &["index"], true).unwrap();
            snapshot.record("controller", Some(name), |_| {}).unwrap();
        }
        for (gone, at) in order.into_iter().enumerate() {
            destroy::destroy(&tree.root, "controller", Some(names[at]), false)
                .unwrap_or_else(|err| panic!("{order:?} {}: {err}", names[at]));
            // What is left is still declared all the way up.
            for left in &order[gone + 1..] {
                let mut list = "src/controllers".to_string();
                for part in names[*left].split('/') {
                    let mods = read(&tree.root, &format!("{list}/mod.rs"));
                    assert!(
                        mods.contains(&format!("pub mod {part};")),
                        "{order:?} {list}"
                    );
                    list = format!("{list}/{part}");
                }
            }
        }
        assert_eq!(files(&tree.root), before, "{order:?}");
    }
}
