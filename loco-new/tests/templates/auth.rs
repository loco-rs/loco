use loco::{
    settings,
    wizard::{AssetsOption, DBOption},
};
use rstest::rstest;

use super::*;
use crate::assertion;

pub fn run_generator(enable_auth: bool, db: DBOption) -> TestGenerator {
    let settings = settings::Settings {
        package_name: "loco-app-test".to_string(),
        module_name: "loco_app_test".to_string(),
        auth: enable_auth,
        db: db.into(),
        ..Default::default()
    };

    TestGenerator::generate(settings)
}

#[rstest]
fn test_config_file_without_auth(
    #[values("config/development.yaml", "config/test.yaml")] config_file: &str,
) {
    let generator = run_generator(false, DBOption::None);
    let content = assertion::yaml::load(generator.path(config_file));
    assertion::yaml::assert_path_is_empty(&content, &["auth"]);
}

#[rstest]
fn test_config_file_with_auth(
    #[values("config/development.yaml", "config/test.yaml")] config_file: &str,
) {
    let generator = run_generator(true, DBOption::Sqlite);
    let content = assertion::yaml::load(generator.path(config_file));
    // `strategies`, `session` and `jwt`.
    assertion::yaml::assert_path_key_count(&content, &["auth"], 3);

    assertion::yaml::assert_path_key_count(&content, &["auth", "jwt"], 2);
}

/// The JWT `location` setting (cookie / query parameter) was undiscoverable:
/// its working YAML is `location: {from: Cookie, name: ..}`, and every wrong
/// shape collapses to `data did not match any variant of untagged enum
/// JWTLocationConfig`. The generated config is where a developer looks first,
/// so the example lives there — and a stray Tera whitespace trim would
/// silently swallow it, which is what this asserts against.
#[test]
fn the_generated_config_shows_how_to_move_the_jwt_out_of_the_header() {
    let generator = run_generator(true, DBOption::Sqlite);
    let raw = std::fs::read_to_string(generator.path("config/development.yaml"))
        .expect("development.yaml should exist");

    assert!(
        raw.contains("# location:") && raw.contains("#   from: Cookie"),
        "the commented `location` example should survive rendering:\n{raw}"
    );
}

/// The starter's sign-in is the authentication generator's output, not a copy
/// of it kept here.
#[test]
fn the_starter_ships_what_the_generator_writes() {
    let generator = run_generator(true, DBOption::Sqlite);
    for file in [
        "src/models/user.rs",
        "src/models/session.rs",
        "src/controllers/sessions.rs",
        "src/controllers/passwords.rs",
        "src/mailers/passwords_mailer.rs",
        "src/jobs/password_reset_job.rs",
        "assets/views/passwords_mailer/reset.html.tera",
        "tests/requests/sessions.rs",
        "licenses/ruby-on-rails.txt",
    ] {
        assert!(generator.path(file).exists(), "{file}");
    }
    for env in ["development", "test", "production"] {
        let config = std::fs::read_to_string(generator.path(&format!("config/{env}.yaml")))
            .expect("a config file");
        assert!(config.contains("strategies: [jwt]"), "{env}:\n{config}");
    }
}

/// Production does not start without `auth.session.secret`, and must not carry
/// one in the file.
#[rstest]
fn a_production_app_with_sign_in_reads_its_secrets(
    #[values(
        AssetsOption::Serverside,
        AssetsOption::Clientside,
        AssetsOption::Inertia,
        AssetsOption::None
    )]
    asset: AssetsOption,
) {
    let generator = TestGenerator::generate(settings::Settings {
        package_name: "loco-app-test".to_string(),
        module_name: "loco_app_test".to_string(),
        auth: true,
        db: DBOption::Sqlite.into(),
        asset: asset.into(),
        ..Default::default()
    });
    let config = std::fs::read_to_string(generator.path("config/production.yaml"))
        .expect("config/production.yaml");
    let auth = config.split("\nauth:").nth(1).expect("an auth block");
    for (block, variable) in [("session", "SESSION_SECRET"), ("jwt", "JWT_SECRET")] {
        let secret = auth
            .split(&format!("\n  {block}:"))
            .nth(1)
            .and_then(|rest| {
                rest.lines()
                    .find_map(|line| line.trim().strip_prefix("secret: "))
            });
        let expected = format!("<%= get_env(name=\"{variable}\") %>");
        assert_eq!(secret, Some(expected.as_str()), "{config}");
    }
}

#[test]
fn test_config_file_development_rand_secret() {
    let generator = run_generator(true, DBOption::Sqlite);
    let content = assertion::yaml::load(generator.path("config/development.yaml"));
    assertion::yaml::assert_path_value_eq_string(
        &content,
        &["auth", "jwt", "secret"],
        "DevelopmentOnly/IhPi3oZCnaWvL2oIeA07mg3ZtJzh0NoAKhdDqpQ2dfgaDFWT",
    );
}

#[test]
fn test_config_file_test_rand_secret() {
    let generator = run_generator(true, DBOption::Sqlite);
    let content = assertion::yaml::load(generator.path("config/test.yaml"));
    assertion::yaml::assert_path_value_eq_string(
        &content,
        &["auth", "jwt", "secret"],
        "TestOnlycIylNhZKp3bM477b3ppzOWkYYmEGbCym4cPB4JQYAfz9f28i",
    );
}

/// Tokens are signed with the bytes the secret encodes, so one that is not
/// standard base64 fails every sign-in.
#[test]
fn the_generated_jwt_secrets_are_base64() {
    let generator = run_generator(true, DBOption::Sqlite);
    for env in ["development", "test"] {
        let content = assertion::yaml::load(generator.path(&format!("config/{env}.yaml")));
        let secret = content["auth"]["jwt"]["secret"].as_str().expect("a secret");
        assert!(
            secret.len().is_multiple_of(4)
                && secret
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '/')),
            "{env}: {secret}"
        );
    }
}

#[rstest]
fn test_app_rs(
    #[values(true, false)] auth: bool,
    #[values(DBOption::None, DBOption::Sqlite)] db: DBOption,
) {
    if auth && !db.enable() {
        return; // the wizard has no such app: users live in the database
    }
    let generator = run_generator(auth, db.clone());
    insta::assert_snapshot!(
        format!("src_app_rs_auth_{:?}_{:?}", auth, db),
        std::fs::read_to_string(generator.path("src/app.rs")).expect("could not open file")
    );
}

#[rstest]
fn test_src_controllers_mod_rs(#[values(true, false)] auth: bool) {
    let generator = run_generator(auth, DBOption::Sqlite);
    let content = std::fs::read_to_string(generator.path("src/controllers/mod.rs"))
        .expect("could not open file");

    if auth {
        assertion::string::assert_line_regex(&content, "(?m)^pub mod sessions;$");
    } else {
        assertion::string::assert_line_regex(&content, "(?m)^pub mod home;$");
    }
}

#[rstest]
fn the_root_answers_without_a_frontend(#[values(true, false)] auth: bool) {
    let generator = run_generator(auth, DBOption::Sqlite);
    for file in ["src/views/mod.rs", "src/controllers/mod.rs"] {
        let content = std::fs::read_to_string(generator.path(file)).expect("could not open file");
        assert!(content.contains("pub mod home;"), "{file}: {content}");
    }
    let routes =
        std::fs::read_to_string(generator.path("src/routes.rs")).expect("could not open file");
    assert!(
        routes.contains("routes.root(controllers::home::current);"),
        "{routes}"
    );
}

#[rstest]
fn test_tests_requests_mod_rs(#[values(true, false)] auth: bool) {
    let generator = run_generator(auth, DBOption::Sqlite);
    let content = std::fs::read_to_string(generator.path("tests/requests/mod.rs"))
        .expect("could not open file");

    if auth {
        assertion::string::assert_line_regex(&content, "(?m)^mod sessions;$");
        assertion::string::assert_line_regex(&content, "(?m)^mod prepare_data;$");
    } else {
        assertion::string::assert_line_regex(&content, "(?m)^mod home;$");
    }
}

#[rstest]
fn test_migrations_mod_rs(#[values(true)] auth: bool) {
    let generator = run_generator(auth, DBOption::Sqlite);
    let content = std::fs::read_to_string(generator.path("src/migrations/mod.rs"))
        .expect("could not open file");

    if auth {
        assertion::string::assert_line_regex(
            &content,
            "(?m)^    m\\d{8}_\\d{6}_create_users_and_sessions,$",
        );
        assert!(content.contains("inject-above"));
    }
    assert!(!generator.path("migration").exists());
}

#[rstest]
fn test_models_mod_rs(#[values(true)] auth: bool) {
    let generator = run_generator(auth, DBOption::Sqlite);
    let content =
        std::fs::read_to_string(generator.path("src/models/mod.rs")).expect("could not open file");

    if auth {
        assertion::string::assert_line_regex(&content, "(?m)^pub mod user;$");
    }
}

#[rstest]
fn test_no_entities_dir(#[values(true)] auth: bool) {
    let generator = run_generator(auth, DBOption::Sqlite);
    assert!(!generator.path("src/models/_entities").exists());
}

#[rstest]
fn test_tests_models_mod_rs(#[values(true, false)] auth: bool) {
    let generator = run_generator(auth, DBOption::Sqlite);
    let content = std::fs::read_to_string(generator.path("tests/models/mod.rs"))
        .expect("could not open file");

    // The generator appends its modules here; the starter has no model tests
    // of its own, and a file that starts blank would not be formatted.
    assert!(content.starts_with("//!"), "{content}");
    assert!(!content.contains("mod "), "{content}");
}
