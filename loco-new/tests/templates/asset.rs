use loco::{
    settings,
    wizard::{AssetsOption, DBOption},
};
use rstest::rstest;

use super::*;
use crate::assertion;

pub fn run_generator(asset: AssetsOption) -> TestGenerator {
    let settings = settings::Settings {
        asset: asset.into(),
        ..Default::default()
    };

    TestGenerator::generate(settings)
}

/// `src/views` only ships for a db app, so anything asserting on it needs a
/// database as well as an asset choice.
pub fn run_generator_with_db(asset: AssetsOption) -> TestGenerator {
    let settings = settings::Settings {
        asset: asset.into(),
        db: DBOption::Sqlite.into(),
        ..Default::default()
    };

    TestGenerator::generate(settings)
}

#[rstest]
fn test_config_file_middleware_when_asset_empty(
    #[values("config/development.yaml", "config/test.yaml")] config_file: &str,
) {
    let generator: TestGenerator = run_generator(AssetsOption::None);
    let content = assertion::yaml::load(generator.path(config_file));

    assertion::yaml::assert_path_is_empty(&content, &["server", "middlewares"]);
}

#[rstest]
fn test_config_file_middleware_asset_server(
    #[values("config/development.yaml", "config/test.yaml")] config_file: &str,
) {
    let generator: TestGenerator = run_generator(AssetsOption::Serverside);
    let content = assertion::yaml::load(generator.path(config_file));

    assertion::yaml::assert_path_is_object(&content, &["server", "middlewares", "static"]);

    let expected: serde_yaml::Value = serde_yaml::from_str(
        r"
enable: true
must_exist: true
precompressed: false
folder:
    uri: /static
    path: assets/static
fallback: assets/static/404.html
",
    )
    .unwrap();
    assertion::yaml::assert_path_value_eq(
        &content,
        &["server", "middlewares", "static"],
        &expected,
    );

    // Server-rendered forms are refused when posted from another site.
    let forgery: serde_yaml::Value = serde_yaml::from_str("enable: true").unwrap();
    assertion::yaml::assert_path_value_eq(
        &content,
        &["server", "middlewares", "forgery_protection"],
        &forgery,
    );
}

#[rstest]
fn test_config_file_middleware_asset_client(
    #[values(("config/development.yaml", true), ("config/test.yaml", false))] config: (&str, bool),
) {
    // The tests run before the frontend is built: they write the types it uses.
    let (config_file, must_exist) = config;
    let generator: TestGenerator = run_generator(AssetsOption::Clientside);
    let content = assertion::yaml::load(generator.path(config_file));

    assertion::yaml::assert_path_is_object(&content, &["server", "middlewares"]);

    let expected: serde_yaml::Value = serde_yaml::from_str(&format!(
        "
fallback:
    enable: false
spa:
    enable: true
    must_exist: {must_exist}
    uri: /
    path: frontend/dist
"
    ))
    .unwrap();
    assertion::yaml::assert_path_value_eq(&content, &["server", "middlewares"], &expected);
}

#[rstest]
fn test_config_file_middleware_asset_inertia(
    #[values("config/development.yaml", "config/test.yaml")] config_file: &str,
) {
    let generator: TestGenerator = run_generator(AssetsOption::Inertia);
    let content = assertion::yaml::load(generator.path(config_file));

    // The app renders every page itself; only the built assets are files.
    assertion::yaml::assert_path_value_eq(
        &content,
        &["server", "middlewares", "static", "folder"],
        &serde_yaml::from_str(r"{ uri: /assets, path: frontend/dist/assets }").unwrap(),
    );
    assertion::yaml::assert_path_value_eq(
        &content,
        &["server", "middlewares", "forgery_protection"],
        &serde_yaml::from_str("enable: true").unwrap(),
    );
}

#[rstest]
fn test_cargo_toml(
    #[values(
        AssetsOption::None,
        AssetsOption::Serverside,
        AssetsOption::Clientside,
        AssetsOption::Inertia
    )]
    asset: AssetsOption,
) {
    let generator = run_generator(asset.clone());
    let content = assertion::toml::load(generator.path("Cargo.toml"));

    insta::assert_snapshot!(
        format!("cargo_dependencies_{:?}", asset),
        content.get("dependencies").unwrap()
    );
}

#[rstest]
fn test_github_ci_yaml(
    #[values(
        AssetsOption::None,
        AssetsOption::Serverside,
        AssetsOption::Clientside,
        AssetsOption::Inertia
    )]
    asset: AssetsOption,
) {
    let generator: TestGenerator = run_generator(asset.clone());
    let content =
        assertion::string::load(generator.path(".github").join("workflows").join("ci.yaml"));

    assert!(
        !content.contains("matrix."),
        "no job has a matrix: {content}"
    );

    let position = |step: &str| content.find(&format!("- name: {step}\n"));
    match asset {
        AssetsOption::Serverside | AssetsOption::None => {
            assert_eq!(position("Build frontend"), None, "{content}");
        }
        AssetsOption::Clientside | AssetsOption::Inertia => {
            // `cargo test` writes the TypeScript types the frontend imports.
            let tests = position("Run cargo test").expect("a test step");
            let node = position("Setup node").expect("a node step");
            let build = position("Build frontend").expect("a frontend step");
            assert!(tests < node && node < build, "{content}");
        }
    }
    let workflow: serde_yaml::Value = serde_yaml::from_str(&content).expect("valid YAML");
    assert!(workflow["jobs"]["test"]["steps"].is_sequence());
}

/// The asset tree itself, not the config that points at it.
///
/// Everything above asserts the YAML each choice produces; nothing asserted the
/// files. A serverside app whose `assets/` never landed serves a `static`
/// middleware pointed at an empty directory — green config, 404s at runtime.
#[test]
fn serverside_ships_the_assets_the_config_points_at() {
    let generator = run_generator(AssetsOption::Serverside);

    for file in [
        "assets/static/404.html",
        "assets/views/home/hello.html",
        "assets/views/errors/404.html",
        "assets/views/errors/500.html",
        "assets/i18n/en-US/main.ftl",
        "assets/shared.ftl",
    ] {
        assert!(
            generator.path(file).exists(),
            "{file} is missing, but the serverside config points at it"
        );
    }
}

/// The error pages, the sign-in pages and the agent skill, which every app has,
/// have text from Rails.
#[rstest]
fn an_app_with_text_from_rails_has_its_notice(
    #[values(
        AssetsOption::Serverside,
        AssetsOption::Clientside,
        AssetsOption::Inertia,
        AssetsOption::None
    )]
    asset: AssetsOption,
) {
    let generator = run_generator(asset);
    let read = |file: &str| std::fs::read_to_string(generator.path(file)).unwrap_or_default();
    for skill in [".claude", ".agents"] {
        let recipe = read(&format!("{skill}/skills/loco/recipes/config.md"));
        assert!(recipe.contains("_key, crypt, salt, certificate"), "{skill}");
    }
    let notice = read("licenses/ruby-on-rails.txt");
    assert!(
        notice.contains("the list of filtered parameters"),
        "{notice}"
    );
    assert!(notice.contains("Permission is hereby granted"), "{notice}");
}

#[rstest]
fn no_asset_tree_without_a_serverside_app(
    #[values(AssetsOption::None, AssetsOption::Clientside, AssetsOption::Inertia)]
    asset: AssetsOption,
) {
    let generator = run_generator(asset);

    assert!(
        !generator.path("assets/views/home/hello.html").exists(),
        "server-rendered views were generated for a non-serverside app"
    );
}

/// The shipped Tera view has to be reachable over HTTP.
///
/// `assets/views/home/hello.html` shipped for a year with a test that rendered
/// it directly and no route that served it, so a serverside app 404'd at `/` —
/// the first URL anyone opens. `tests/views` could not catch that: rendering a
/// template and routing to it are different things.
#[test]
fn serverside_routes_a_page_at_the_root() {
    let generator = run_generator(AssetsOption::Serverside);

    let controller = assertion::string::load(generator.path("src/controllers/page.rs"));
    assertion::string::assert_contains(
        &controller,
        r#"format::render().view(&v, "home/hello.html""#,
    );

    let modules = assertion::string::load(generator.path("src/controllers/mod.rs"));
    assertion::string::assert_contains(&modules, "pub mod page;");

    let app = assertion::string::load(generator.path("src/routes.rs"));
    assertion::string::assert_contains(&app, "routes.root(controllers::page::index);");
}

#[rstest]
fn no_root_page_controller_without_a_serverside_app(
    #[values(AssetsOption::None, AssetsOption::Clientside, AssetsOption::Inertia)]
    asset: AssetsOption,
) {
    let generator = run_generator(asset);

    assert!(
        !generator.path("src/controllers/page.rs").exists(),
        "the server-rendered page controller was generated for a non-serverside app"
    );

    let modules = assertion::string::load(generator.path("src/controllers/mod.rs"));
    assert!(
        !modules.contains("pub mod page;"),
        "controllers/mod.rs declares `page` in a non-serverside app"
    );
}

/// `#[ts(export)]` writes TypeScript during `cargo test`, so it must only
/// appear when there is a frontend to write into.
///
/// `src/views` ships for every db app, whatever its assets, but the unconditional
/// export attribute meant running the test suite in an `--assets none` app
/// conjured a `frontend/src/bindings/` tree out of nothing.
#[rstest]
fn views_only_export_typescript_when_there_is_a_frontend(
    #[values(AssetsOption::None, AssetsOption::Serverside)] asset: AssetsOption,
) {
    let generator = run_generator_with_db(asset);
    let dtos = assertion::string::load(generator.path("src/views/common.rs"));

    assert!(
        !dtos.contains("ts(export"),
        "an app with no frontend still writes ts-rs bindings on `cargo test`:\n{dtos}"
    );
}

#[rstest]
fn views_export_typescript_for_the_frontend(
    #[values(AssetsOption::Clientside, AssetsOption::Inertia)] asset: AssetsOption,
) {
    let generator = run_generator_with_db(asset);
    let dtos = assertion::string::load(generator.path("src/views/common.rs"));

    assertion::string::assert_contains(
        &dtos,
        r#"#[ts(export, export_to = "../frontend/src/bindings/")]"#,
    );
}
