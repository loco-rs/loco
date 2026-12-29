//! Generated code is added where the app's source parses to, not where a line
//! of it looks right, and a generator writes all of its files or none.

use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

use loco_gen::{generate, AppInfo, Component, RRgen, Result};
use rstest::rstest;

const ROUTES: &str = "use crate::controllers;\n\npub fn draw(routes: &mut RouteSet) {\n    \
                      routes.root(controllers::home::index);\n}\n";
const APP: &str = "impl Hooks for App {\n    fn jobs(jobs: &mut Jobs) {\n        \
                   jobs.register::<A>();\n    }\n}\n";
const MIGRATIONS: &str = "loco_rs::orm::migrations!(crate = loco_rs::orm;\n    m1,\n);\n";

fn app(routes: &str, app: &str, migrations: &str) -> tree_fs::Tree {
    tree_fs::TreeBuilder::default()
        .drop(true)
        .add("src/lib.rs", "pub mod app;\n")
        .add("src/routes.rs", routes)
        .add("src/app.rs", app)
        .add("src/migrations/mod.rs", migrations)
        .add("tests/mod.rs", "mod requests;\n")
        .add_empty("tests/requests/mod.rs")
        .add(
            "config/development.yaml",
            "server:\n  port: 5150\ndatabase:\n  uri: sqlite://a\n",
        )
        .add("config/test.yaml", "server:\n  port: 5150\n")
        .add(
            "Cargo.toml",
            "[package]\nname = \"tester\"\n\n[dependencies]\n",
        )
        .create()
        .unwrap()
}

fn run(root: &Path, component: Component) -> Result<()> {
    generate(
        &RRgen::with_working_dir(root).quiet(),
        component,
        &AppInfo {
            app_name: "tester".to_string(),
            working_dir: root.to_path_buf(),
        },
    )
    .map(|_| ())
}

fn fields() -> Vec<(String, String)> {
    vec![("title".to_string(), "string!".to_string())]
}

fn model(name: &str) -> Component {
    Component::Model {
        name: name.to_string(),
        with_tz: true,
        fields: fields(),
    }
}

fn scaffold(name: &str) -> Component {
    Component::Scaffold {
        name: name.to_string(),
        with_tz: true,
        fields: fields(),
        frontend: false,
        auth: false,
    }
}

fn controller() -> Component {
    Component::Controller {
        name: "pages".to_string(),
        actions: vec!["about".to_string()],
        auth: false,
    }
}

fn job() -> Component {
    Component::Job {
        name: "tidy".to_string(),
    }
}

/// Every file below `root`.
fn tree(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut files = BTreeMap::new();
    let mut folders = vec![root.to_path_buf()];
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path);
            } else {
                let content = fs::read(&path).unwrap();
                files.insert(path, content);
            }
        }
    }
    files
}

/// The body of the function `name`, wherever the file has it.
fn body(source: &str, name: &str) -> String {
    let file = syn::parse_file(source).unwrap_or_else(|err| panic!("{err} in\n{source}"));
    let block = file
        .items
        .iter()
        .find_map(|item| match item {
            syn::Item::Fn(f) if f.sig.ident == name => Some(&*f.block),
            syn::Item::Impl(item) => item.items.iter().find_map(|item| match item {
                syn::ImplItem::Fn(f) if f.sig.ident == name => Some(&f.block),
                _ => None,
            }),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no fn {name} in\n{source}"));
    let span = block.brace_token.span;
    source[span.open().byte_range().end..span.close().byte_range().start].to_string()
}

#[rstest]
#[case::several_lines(
    "use crate::controllers;\npub fn draw(\n    routes: &mut RouteSet,\n) {\n}\n"
)]
#[case::one_line("use crate::controllers;\npub fn draw(routes: &mut RouteSet) {}\n")]
#[case::one_line_with_a_route(
    "use crate::controllers;\npub fn draw(routes: &mut RouteSet) { routes.root(controllers::a); }\n"
)]
#[case::brace_below("use crate::controllers;\npub fn draw(routes: &mut RouteSet)\n{\n}\n")]
fn routes_are_drawn_inside_draw(#[case] routes: &str) {
    for (component, route) in [
        (controller(), "controllers::pages::about"),
        (scaffold("post"), "controllers::posts"),
        (Component::Authentication {}, "controllers::sessions"),
        (
            Component::OAuth {
                provider: "github".to_string(),
            },
            "controllers::oauth",
        ),
        (Component::Attachments {}, "loco_rs::attachments::routes"),
    ] {
        let app = app(routes, APP, MIGRATIONS);
        let what = format!("{component:?}");
        run(&app.root, component).unwrap_or_else(|err| panic!("{what}: {err}"));
        let routes = fs::read_to_string(app.root.join("src/routes.rs")).unwrap();
        assert!(body(&routes, "draw").contains(route), "{what}:\n{routes}");
    }
}

/// An app may have one `draw` for each `#[cfg(..)]`. Every one gets the routes, and `destroy` takes
/// them out of every one.
#[rstest]
#[case::controller("controller", "pages", controller(), "controllers::pages::about")]
#[case::scaffold("scaffold", "post", scaffold("post"), "controllers::posts")]
fn every_variant_of_draw_is_wired_and_undone(
    #[case] generator: &str,
    #[case] name: &str,
    #[case] component: Component,
    #[case] route: &str,
) {
    let routes = "use crate::controllers;\n\n#[cfg(not(feature = \"admin\"))]\n\
                  pub fn draw(routes: &mut RouteSet) {\n    routes.root(controllers::home::index);\n}\n\n\
                  #[cfg(feature = \"admin\")]\npub fn draw(routes: &mut RouteSet) {\n    \
                  routes.root(controllers::admin::index);\n}\n";
    let app = app(routes, APP, MIGRATIONS);
    let before = tree(&app.root);
    let snapshot = loco_gen::destroy::Snapshot::take(&app.root).unwrap();
    run(&app.root, component).unwrap();
    snapshot.record(generator, Some(name), |_| {}).unwrap();

    let wired = fs::read_to_string(app.root.join("src/routes.rs")).unwrap();
    let (first, second) = wired.split_once("#[cfg(feature").unwrap();
    assert!(first.contains(route), "{wired}");
    assert!(second.contains(route), "{wired}");

    loco_gen::destroy::destroy(&app.root, generator, Some(name), false).unwrap();
    assert_eq!(tree(&app.root), before);
}

/// rustfmt sorts the modules a run adds, and takes the attribute above one along.
#[test]
fn sign_in_is_undone_after_formatting() {
    let app = app(ROUTES, APP, MIGRATIONS);
    let requests = app.root.join("tests/requests/mod.rs");
    fs::create_dir_all(requests.parent().unwrap()).unwrap();
    fs::write(&requests, "mod home;\n").unwrap();
    let before = tree(&app.root);
    let snapshot = loco_gen::destroy::Snapshot::take(&app.root).unwrap();
    run(&app.root, Component::Authentication {}).unwrap();
    snapshot
        .record("authentication", None, |files| {
            loco_gen::format::files(&app.root, files);
        })
        .unwrap();
    let wired = fs::read_to_string(&requests).unwrap();
    assert!(
        wired.contains("mod passwords;\n#[allow(dead_code)]\nmod prepare_data;\n"),
        "{wired}"
    );

    loco_gen::destroy::destroy(&app.root, "authentication", None, false).unwrap();
    assert_eq!(tree(&app.root), before);
}

/// The same for the hooks, the list of migrations and a model that a reference adds to.
#[test]
fn every_variant_of_the_other_places_is_wired_and_undone() {
    const NOT: &str = "#[cfg(not(feature = \"admin\"))]\n";
    const ADMIN: &str = "#[cfg(feature = \"admin\")]\n";
    let post = "#[model]\npub struct Post {\n    pub id: Id<Self>,\n}\n";
    let twice = |source: &str| format!("{NOT}{source}\n{ADMIN}{source}");
    let app = app(ROUTES, &twice(APP), &twice(MIGRATIONS));
    fs::create_dir_all(app.root.join("src/models")).unwrap();
    fs::write(
        app.root.join("src/lib.rs"),
        "pub mod app;\npub mod models;\n",
    )
    .unwrap();
    fs::write(app.root.join("src/models/mod.rs"), "pub mod post;\n").unwrap();
    fs::write(app.root.join("src/models/post.rs"), twice(post)).unwrap();
    let before = tree(&app.root);

    let comment = Component::Model {
        name: "comment".to_string(),
        with_tz: true,
        fields: vec![("post".to_string(), "references".to_string())],
    };
    for (generator, name, component, added) in [
        ("job", "tidy", job(), vec![("src/app.rs", "TidyJob>()")]),
        (
            "model",
            "comment",
            comment,
            vec![
                ("src/app.rs", "comment::Comment"),
                ("src/migrations/mod.rs", "create_comments"),
                ("src/models/post.rs", "has_many"),
            ],
        ),
    ] {
        let snapshot = loco_gen::destroy::Snapshot::take(&app.root).unwrap();
        run(&app.root, component).unwrap();
        snapshot.record(generator, Some(name), |_| {}).unwrap();
        for (file, code) in added {
            let wired = fs::read_to_string(app.root.join(file)).unwrap();
            let (first, second) = wired.split_once(ADMIN).unwrap();
            assert!(first.contains(code), "{file}:\n{wired}");
            assert!(second.contains(code), "{file}:\n{wired}");
        }
        loco_gen::destroy::destroy(&app.root, generator, Some(name), false).unwrap();
        assert_eq!(tree(&app.root), before);
    }
}

#[rstest]
#[case::several_lines(
    "impl Hooks for App {\n    fn jobs(\n        jobs: &mut Jobs,\n    ) {\n    }\n}\n"
)]
#[case::one_line("impl Hooks for App { fn jobs(jobs: &mut Jobs) {} }\n")]
#[case::without_the_method("impl Hooks for App {}\n")]
#[case::with_a_generic_path(
    "impl loco_rs::app::Hooks for App {\n    fn jobs(_jobs: &mut Jobs) {}\n}\n"
)]
fn a_job_is_registered_inside_jobs(#[case] source: &str) {
    let app = app(ROUTES, source, MIGRATIONS);
    run(&app.root, job()).unwrap();
    let source = fs::read_to_string(app.root.join("src/app.rs")).unwrap();
    assert!(body(&source, "jobs").contains("TidyJob>()"), "{source}");
}

#[rstest]
#[case::routes(
    scaffold("post"),
    "pub fn routes() {}\n",
    APP,
    MIGRATIONS,
    "src/routes.rs"
)]
#[case::migrations(
    scaffold("post"),
    ROUTES,
    APP,
    "pub fn all() {}\n",
    "src/migrations/mod.rs"
)]
#[case::app(
    scaffold("post"),
    ROUTES,
    "pub struct App;\n",
    MIGRATIONS,
    "src/app.rs"
)]
#[case::unparsable(job(), ROUTES, "impl Hooks for App {\n", MIGRATIONS, "src/app.rs")]
#[case::sign_in(Component::Authentication {}, "pub fn routes() {}\n", APP, MIGRATIONS, "src/routes.rs")]
fn a_generator_that_cannot_wire_its_code_changes_nothing(
    #[case] component: Component,
    #[case] routes: &str,
    #[case] source: &str,
    #[case] migrations: &str,
    #[case] named: &str,
) {
    let app = app(routes, source, migrations);
    let before = tree(&app.root);
    let err = run(&app.root, component).unwrap_err().to_string();
    assert!(err.contains(named), "{err}");
    assert!(before == tree(&app.root), "files changed: {err}");
}

#[test]
fn windows_line_endings_stay() {
    let app = app(ROUTES, &APP.replace('\n', "\r\n"), MIGRATIONS);
    run(&app.root, job()).unwrap();
    let source = fs::read_to_string(app.root.join("src/app.rs")).unwrap();
    assert!(source.contains("TidyJob"), "{source}");
    assert_eq!(
        source.matches('\n').count(),
        source.matches("\r\n").count(),
        "{source:?}"
    );
}

/// The example apps differ in layout: no marker comments, test targets of their
/// own, controllers imported one by one.
#[rstest]
fn every_generator_works_in_the_example_apps(
    #[values("demo", "golden_blog", "orm_blog", "orm_saas", "reference_spa")] example: &str,
) {
    let source = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../examples")
        .join(example);
    let copy = tree_fs::TreeBuilder::default().drop(true).create().unwrap();
    for folder in ["src", "tests", "config", "frontend/src"] {
        if !source.join(folder).exists() {
            continue;
        }
        for (path, content) in tree(&source.join(folder)) {
            let to = copy.root.join(path.strip_prefix(&source).unwrap());
            fs::create_dir_all(to.parent().unwrap()).unwrap();
            fs::write(to, content).unwrap();
        }
    }
    fs::copy(source.join("Cargo.toml"), copy.root.join("Cargo.toml")).unwrap();

    let name = |name: &str| name.to_string();
    for component in [
        model("gadget"),
        scaffold("widget"),
        controller(),
        job(),
        Component::Task {
            name: name("sweep"),
        },
        Component::Mailer {
            name: name("digest"),
            actions: vec![name("weekly")],
        },
        Component::Notifier {
            name: name("outage"),
        },
        Component::Data {
            name: name("prices"),
        },
        Component::Attachments {},
        Component::Migration {
            name: name("AddSizeToWidgets"),
            with_tz: true,
            fields: vec![(name("size"), name("int"))],
        },
    ] {
        let what = format!("{component:?}");
        run(&copy.root, component).unwrap_or_else(|err| panic!("{what} in {example}: {err}"));
    }

    let files = tree(&copy.root);
    for (path, content) in &files {
        if path.extension().is_some_and(|ext| ext == "rs") {
            let content = String::from_utf8_lossy(content);
            syn::parse_file(&content)
                .unwrap_or_else(|err| panic!("{}: {err}\n{content}", path.display()));
        }
    }
    let read = |path: &str| fs::read_to_string(copy.root.join(path)).unwrap();
    let app = read("src/app.rs");
    assert!(body(&app, "jobs").contains("TidyJob"), "{app}");
    assert!(body(&app, "tasks").contains("Sweep"), "{app}");
    assert!(body(&app, "models").contains("Gadget"), "{app}");
    assert!(body(&app, "models").contains("Widget"), "{app}");
    let migrations = read("src/migrations/mod.rs");
    for migration in ["_gadgets,", "_widgets,", "_add_size_to_widgets,"] {
        assert!(migrations.contains(migration), "{migrations}");
    }
}
