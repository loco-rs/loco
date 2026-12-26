use loco::{settings, wizard::DBOption};

use super::*;
use crate::assertion;

pub fn run_generator(default_features: bool, names: &[&str]) -> TestGenerator {
    let settings = settings::Settings {
        features: settings::Features {
            default_features,
            names: names.iter().map(std::string::ToString::to_string).collect(),
        },
        ..Default::default()
    };

    TestGenerator::generate(settings)
}

fn with_database() -> TestGenerator {
    TestGenerator::generate(settings::Settings {
        db: DBOption::Sqlite.into(),
        ..Default::default()
    })
}

#[test]
fn test_cargo_toml_with_default_features_and_empty_names() {
    let generator = run_generator(true, &[]);
    let content = assertion::toml::load(generator.path("Cargo.toml"));
    assertion::toml::assert_path_exists(&content, &["workspace", "dependencies", "loco-rs"]);
    assertion::toml::assert_path_is_empty(
        &content,
        &["workspace", "dependencies", "loco-rs", "default-features"],
    );
}

#[test]
fn test_cargo_toml_without_default_features_and_empty_names() {
    let generator = run_generator(false, &[]);
    let content = assertion::toml::load(generator.path("Cargo.toml"));
    assertion::toml::eq_path_value_eq_bool(
        &content,
        &["workspace", "dependencies", "loco-rs", "default-features"],
        false,
    );
}

#[test]
fn test_cargo_toml_with_features() {
    let generator = run_generator(false, &["foo", "bar"]);
    let content = assertion::toml::load(generator.path("Cargo.toml"));
    assertion::toml::assert_path_value_eq_array(
        &content,
        &["dependencies", "loco-rs", "features"],
        &[
            toml::Value::String("foo".to_string()),
            toml::Value::String("bar".to_string()),
        ],
    );
}

#[test]
fn test_cargo_toml_without_features() {
    let generator = run_generator(false, &[]);
    let content = assertion::toml::load(generator.path("Cargo.toml"));
    assert!(
        content["dependencies"]["loco-rs"]
            .as_table()
            .is_some_and(|t| !t.contains_key("features")),
        "{content:?}"
    );
}

/// Generated apps test with `testing`. `testing-html` pulls in
/// `scraper`, and the first `cargo test` then recompiles sea-orm, sqlx and url
/// with different features than `cargo build` used.
#[test]
fn test_dev_dependency_uses_testing() {
    let generator = run_generator(true, &[]);
    let content = assertion::toml::load(generator.path("Cargo.toml"));
    assertion::toml::assert_path_value_eq_array(
        &content,
        &["dev-dependencies", "loco-rs", "features"],
        &[toml::Value::String("testing".to_string())],
    );
}

#[test]
fn test_dependencies_build_without_debug_info() {
    let generator = run_generator(true, &[]);
    let content = assertion::toml::load(generator.path("Cargo.toml"));
    assertion::toml::eq_path_value_eq_bool(
        &content,
        &["profile", "dev", "package", "*", "debug"],
        false,
    );
}

/// Cargo runs ThinLTO inside each dependency the development profile optimises,
/// unless the profile turns it off.
#[test]
fn test_optimised_dependencies_build_without_lto() {
    let generator = run_generator(true, &[]);
    let content = assertion::toml::load(generator.path("Cargo.toml"));
    assertion::toml::assert_path_value_eq_string(&content, &["profile", "dev", "lto"], "off");
}

/// Everything but `console`, `eval` and `runner` compiles without them.
#[test]
fn test_the_console_is_not_a_default_feature() {
    let generator = with_database();
    let content = assertion::toml::load(generator.path("Cargo.toml"));
    let features = content["features"].as_table().unwrap();
    assert_eq!(features["console"][0].as_str(), Some("loco-rs/console"));
    assert!(!features.contains_key("default"), "{features:?}");
}

/// The generators are compiled only with debug assertions, which the other
/// dependencies build without.
#[test]
fn test_the_framework_keeps_its_checks_in_development() {
    let generator = with_database();
    let content = assertion::toml::load(generator.path("Cargo.toml"));
    let packages = &content["profile"]["dev"]["package"];
    let checks = |name: &str| packages[name]["debug-assertions"].as_bool();
    assert_eq!(checks("*"), Some(false));
    for name in ["loco-rs", "loco-core", "loco-gen", "loco-orm"] {
        assert_eq!(checks(name), Some(true), "{name}");
    }
}

/// The two framework crates take twice as long as one unit, and the app waits
/// for them.
#[test]
fn test_release_dependencies_build_as_one_unit() {
    let generator = with_database();
    let content = assertion::toml::load(generator.path("Cargo.toml"));
    let packages = &content["profile"]["release"]["package"];
    let units = |name: &str| packages[name]["codegen-units"].as_integer();
    assert_eq!(units("*"), Some(1));
    assert_eq!(units("loco-orm"), Some(16));
    assert_eq!(units("loco-core"), Some(16));
}
