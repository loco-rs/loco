use loco::settings;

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
            toml::Value::String("macros".to_string()),
        ],
    );
}

/// `macros` (`#[derive(HttpError)]`) is always on, whatever else is picked.
#[test]
fn test_cargo_toml_without_features() {
    let generator = run_generator(false, &[]);
    let content = assertion::toml::load(generator.path("Cargo.toml"));
    assertion::toml::assert_path_value_eq_array(
        &content,
        &["dependencies", "loco-rs", "features"],
        &[toml::Value::String("macros".to_string())],
    );
}

#[test]
fn test_cargo_toml_does_not_repeat_macros() {
    let generator = run_generator(false, &["macros", "foo"]);
    let content = assertion::toml::load(generator.path("Cargo.toml"));
    assertion::toml::assert_path_value_eq_array(
        &content,
        &["dependencies", "loco-rs", "features"],
        &[
            toml::Value::String("macros".to_string()),
            toml::Value::String("foo".to_string()),
        ],
    );
}

/// Generated apps test with `testing-core`. The full `testing` feature pulls in
/// `scraper`, and the first `cargo test` then recompiles sea-orm, sqlx and url
/// with different features than `cargo build` used.
#[test]
fn test_dev_dependency_uses_testing_core() {
    let generator = run_generator(true, &[]);
    let content = assertion::toml::load(generator.path("Cargo.toml"));
    assertion::toml::assert_path_value_eq_array(
        &content,
        &["dev-dependencies", "loco-rs", "features"],
        &[toml::Value::String("testing-core".to_string())],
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

// `kind: InMem` does not deserialize without the `cache_inmem` feature, so the
// generated configs only select it when the feature is compiled in.
#[test]
fn test_cache_block_is_omitted_without_cache_inmem() {
    let generator = run_generator(false, &[]);
    for config_file in ["config/development.yaml", "config/test.yaml"] {
        let content = assertion::yaml::load(generator.path(config_file));
        assert!(
            assertion::yaml::get_value_at_path(&content, &["cache"]).is_none(),
            "{config_file} selects a cache the app was not compiled with"
        );
    }
}

#[test]
fn test_cache_block_is_present_with_cache_inmem() {
    let generator = run_generator(false, &["cache_inmem"]);
    let content = assertion::yaml::load(generator.path("config/development.yaml"));
    assertion::yaml::assert_path_value_eq_string(&content, &["cache", "kind"], "InMem");
}
