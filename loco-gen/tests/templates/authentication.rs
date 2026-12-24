use super::utils::{without_secrets, ROUTES_RS};
use insta::assert_snapshot;
use loco_gen::{generate, AppInfo, Component, RRgen};
use std::fs;

const APP_RS: &str = "pub struct App;
impl Hooks for App {
    fn routes(routes: &mut RouteSet) {
        routes::draw(routes);
    }
}
";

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
loco-rs = { version = \"2.0\", default-features = false, features = [\"sqlite\"] }
";

/// An app whose pages are `html`, `inertia` or, for `api`, none.
fn app(kind: &str) -> tree_fs::Tree {
    let mut tree = tree_fs::TreeBuilder::default()
        .drop(true)
        .add("src/lib.rs", "pub mod app;\npub mod controllers;\n")
        .add_empty("src/controllers/mod.rs")
        .add("src/migrations/mod.rs", MIGRATIONS)
        .add("src/app.rs", APP_RS)
        .add("src/routes.rs", ROUTES_RS)
        .add("config/development.yaml", CONFIG)
        .add("config/production.yaml", "server:\n  port: 5150\n")
        .add("tests/mod.rs", "mod support;\n")
        .add_empty("tests/models/mod.rs")
        .add("src/views/mod.rs", "pub mod common;\n")
        .add("Cargo.toml", CARGO_TOML);
    match kind {
        "html" => tree = tree.add_empty("src/initializers/view_engine.rs"),
        "inertia" => {
            tree = tree.add(
                "frontend/package.json",
                r#"{ "dependencies": { "@inertiajs/react": "^3" } }"#,
            );
        }
        _ => {}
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

    for kind in ["html", "inertia", "api"] {
        let html = kind == "html";
        let tree = app(kind);
        run(&tree).unwrap();
        for file in [
            "src/controllers/sessions.rs",
            "src/controllers/passwords.rs",
            "src/jobs/password_reset_job.rs",
            "tests/requests/sessions.rs",
            "tests/requests/passwords.rs",
            "tests/requests/prepare_data.rs",
            "tests/fixtures/users.yml",
        ] {
            assert_snapshot!(
                format!("generate[{kind}_{}]", file.replace(['/', '.'], "_")),
                read(&tree, file)
            );
        }
        assert_snapshot!(format!("inject[{kind}_app_rs]"), read(&tree, "src/app.rs"));
        assert_snapshot!(
            format!("inject[{kind}_routes_rs]"),
            read(&tree, "src/routes.rs")
        );
        for env in ["development", "production"] {
            assert_snapshot!(
                format!("inject[{kind}_{env}_yaml]"),
                without_secrets(&read(&tree, &format!("config/{env}.yaml")))
            );
        }
        if html {
            assert_snapshot!("generate[migration]", migration(&tree));
            assert_snapshot!("generate[user]", read(&tree, "src/models/user.rs"));
            assert_snapshot!("generate[session]", read(&tree, "src/models/session.rs"));
            assert_snapshot!("inject[cargo_toml]", read(&tree, "Cargo.toml"));
            assert_snapshot!("inject[lib_rs]", read(&tree, "src/lib.rs"));
        }
        // The queue gets the address, never the link: the token is made in the job.
        let passwords = read(&tree, "src/controllers/passwords.rs");
        assert!(passwords.contains("PasswordResetJob::set()"));
        assert!(!passwords.contains("deliver_later"), "{passwords}");
        assert!(read(&tree, "src/app.rs").contains("PasswordResetJob"));
        assert_eq!(
            tree.root.join("assets/views/sessions/new.html").exists(),
            html
        );
        for page in ["sessions/New", "passwords/New", "passwords/Edit"] {
            let page = tree.root.join(format!("frontend/src/pages/{page}.tsx"));
            assert_eq!(page.exists(), kind == "inertia", "{}", page.display());
        }
        assert!(read(&tree, "tests/mod.rs").contains("mod requests;"));
    }
}

/// The generated sign-in reuses Rails' texts, so the app gets Rails' notice.
#[test]
fn the_app_gets_the_notice_of_rails() {
    let notice = include_str!("../../../loco-new/base_template/licenses/ruby-on-rails.txt");
    assert!(notice.contains("Copyright (c) David Heinemeier Hansson"));
    assert!(notice.contains("Permission is hereby granted, free of charge"));
    for kind in ["html", "inertia", "api"] {
        let tree = app(kind);
        run(&tree).unwrap();
        // The copy `loco new` writes is the same file.
        assert_eq!(
            read(&tree, "licenses/ruby-on-rails.txt").trim_end(),
            notice.trim_end(),
            "{kind}"
        );
    }
}

#[test]
fn an_app_without_a_routes_file_is_told_and_left_alone() {
    let tree = app("html");
    fs::remove_file(tree.root.join("src/routes.rs")).unwrap();
    let err = run(&tree).unwrap_err().to_string();
    assert!(err.contains("src/routes.rs"), "{err}");
    assert_eq!(read(&tree, "config/development.yaml"), CONFIG);
    assert!(!tree.root.join("src/models/user.rs").exists());
}

#[test]
fn an_app_that_has_users_is_left_alone() {
    for taken in ["user", "users", "session"] {
        let tree = app("html");
        fs::create_dir_all(tree.root.join("src/models")).unwrap();
        fs::write(
            tree.root.join(format!("src/models/{taken}.rs")),
            "// mine\n",
        )
        .unwrap();

        let err = run(&tree).unwrap_err().to_string();
        assert!(err.contains(&format!("src/models/{taken}.rs")), "{err}");
        assert_eq!(read(&tree, "config/development.yaml"), CONFIG);
        assert_eq!(read(&tree, "src/app.rs"), APP_RS);
        assert!(!tree.root.join("src/controllers/sessions.rs").exists());
    }
}

/// The mail for a known address is written after the answer has gone out, so
/// the work does not show in the time the answer takes.
#[rstest::rstest]
fn the_reset_mail_waits_for_the_answer(#[values("html", "inertia", "api")] kind: &str) {
    let tree = app(kind);
    run(&tree).expect("generate");
    let controller = read(&tree, "src/controllers/passwords.rs");
    assert!(
        controller.contains(".wait(RESET_MAIL_DELAY)"),
        "{controller}"
    );
    assert!(!controller.contains("find_by_email"), "{controller}");
}

#[test]
fn an_app_with_sign_in_is_told_so() {
    let tree = app("api");
    run(&tree).unwrap();
    let before = read(&tree, "src/app.rs");

    let err = run(&tree).unwrap_err().to_string();
    assert!(err.contains("already has sign-in"), "{err}");
    assert!(!err.contains("Move your users"), "{err}");
    assert_eq!(read(&tree, "src/app.rs"), before);
}

#[test]
fn other_generators_follow_the_app_sign_in() {
    let tree = app("api");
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
    assert!(
        notes.contains("models::{note::Note, user::User}"),
        "{notes}"
    );
    assert!(!notes.contains("JWT"), "{notes}");
    assert!(read(&tree, "src/models/note.rs").contains("use super::user::User;"));

    let mut settings = insta::Settings::clone_current();
    settings.set_prepend_module_to_snapshot(false);
    settings.set_snapshot_suffix("authentication");
    let _guard = settings.bind_to_scope();
    assert_snapshot!("inject[scaffolds_routes_rs]", read(&tree, "src/routes.rs"));
}

#[test]
fn lists_the_models_in_an_app_with_the_hook() {
    let hook = |listed: &str| {
        format!(
            "pub struct App;\nimpl Hooks for App {{\n    fn models(models: &mut Models) {{\n        \
             // models-inject (do not remove)\n{listed}    }}\n}}\n"
        )
    };
    for (listed, user) in [
        ("", "register::<crate::models::user::User>"),
        ("        models.register::<User>();\n", "register::<User>"),
    ] {
        let tree = app("api");
        fs::write(tree.root.join("src/app.rs"), hook(listed)).unwrap();
        run(&tree).unwrap();
        let app = read(&tree, "src/app.rs");
        assert!(app.contains(user), "{app}");
        assert_eq!(app.matches("User>();").count(), 1, "{app}");
        assert!(
            app.contains("register::<crate::models::session::Session>"),
            "{app}"
        );
    }
}

/// A JSON API signs its tokens, so every environment gets a secret for them.
#[test]
fn an_api_without_jwt_settings_gets_them() {
    let tree = app("api");
    let config = "server:\n  port: 5150\n\nworkers:\n  mode: BackgroundAsync\n";
    for env in ["development", "test", "production"] {
        fs::write(tree.root.join(format!("config/{env}.yaml")), config).unwrap();
    }
    run(&tree).unwrap();
    for env in ["development", "test"] {
        let config: serde_json::Value =
            serde_yaml::from_str(&read(&tree, &format!("config/{env}.yaml"))).unwrap();
        let jwt = &config["auth"]["jwt"];
        assert_eq!(jwt["expiration"], 604_800, "{config}");
        let secret = jwt["secret"].as_str().expect("a secret");
        assert!(
            secret.len() >= 32 && secret.len().is_multiple_of(4),
            "{secret}"
        );
        assert_eq!(config["workers"]["mode"], "BackgroundAsync");
    }
    let production = read(&tree, "config/production.yaml");
    assert!(
        production.contains("    secret: <%= get_env(name=\"JWT_SECRET\") %>\n"),
        "{production}"
    );

    // Pages use the cookie, and need no token.
    let tree = app("html");
    run(&tree).unwrap();
    assert!(!read(&tree, "config/production.yaml").contains("jwt:"));
}

/// Generated tests reach the database one way: inside `app.scope`.
#[test]
fn no_template_names_the_test_database() {
    for file in loco_gen::template::collect_files() {
        let text = file.contents_utf8().unwrap_or_default();
        assert!(!text.contains("app.ctx.db"), "{}", file.path().display());
    }
}

/// A body that does not parse goes back to the form, as a wrong password does.
#[test]
fn an_inertia_sign_in_answers_every_body_with_a_redirect() {
    let tree = app("inertia");
    run(&tree).unwrap();
    for (file, forms) in [("sessions", 1), ("passwords", 2)] {
        let controller = read(&tree, &format!("src/controllers/{file}.rs"));
        assert_eq!(controller.matches("Err(invalid) =>").count(), forms);
        assert!(!controller.contains("    Json(params)"), "{controller}");
    }
}
