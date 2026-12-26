//! Coverage for the clientside SPA the wizard emits.
//!
//! The rest of this directory tests the *config* the asset choice produces;
//! nothing tested the emitted `frontend/` tree itself. Four defects survived a
//! green wizard matrix because of that gap — no sign-up page in an app whose
//! headline feature is built-in auth, a dev proxy hardcoded to a port the
//! backend lets you override, and a home page that never links anywhere.
//!
//! These are property assertions, not snapshots, on purpose. A snapshot freezes
//! whatever the template emitted the day it was written, so it cannot fail for a
//! defect that predates it. Every test here states something that must be true
//! of *any* future version of the template.

use loco::{
    settings,
    wizard::{self, AssetsOption, BackgroundOption, DBOption},
    OS,
};
use rstest::rstest;

use super::*;
use crate::assertion;

fn run_generator(asset: AssetsOption) -> TestGenerator {
    let settings = settings::Settings {
        asset: asset.into(),
        ..Default::default()
    };

    TestGenerator::generate(settings)
}

#[test]
fn login_offers_a_password_reset() {
    let generator = run_generator(AssetsOption::Clientside);
    let content = assertion::string::load(generator.path("frontend/src/auth/Login.tsx"));

    assertion::string::assert_contains(&content, "\"/api/session\"");
    assertion::string::assert_contains(&content, "/passwords/new");
    // Anything that reads as an instruction to leave the app is a defect.
    assertion::string::assert_not_contains(&content, "curl");
}

#[test]
fn the_password_pages_are_reachable() {
    let generator = run_generator(AssetsOption::Clientside);
    let content = assertion::string::load(generator.path("frontend/src/routes.tsx"));

    // The second is the link `PasswordsMailer` sends.
    assertion::string::assert_contains(&content, "'passwords/new'");
    assertion::string::assert_contains(&content, "'passwords/:token/edit'");
    assert!(generator
        .path("frontend/src/auth/ForgotPassword.tsx")
        .exists());
    assert!(generator
        .path("frontend/src/auth/ResetPassword.tsx")
        .exists());
}

#[rstest]
fn the_dev_proxy_follows_the_port_the_backend_actually_uses(
    #[values(AssetsOption::Clientside, AssetsOption::Inertia)] asset: AssetsOption,
) {
    let generator = run_generator(asset);
    let content = assertion::string::load(generator.path("frontend/vite.config.ts"));

    // `config/development.yaml` renders `port: get_env(name="PORT", ...)`, so
    // the backend port is overridable. A literal here silently points the proxy
    // at 5150 the moment anyone overrides it.
    assertion::string::assert_not_contains(&content, "http://localhost:5150");
    assertion::string::assert_contains(&content, "PORT");
}

#[rstest]
fn the_home_page_can_link_to_scaffolded_resources(
    #[values(AssetsOption::Clientside, AssetsOption::Inertia)] asset: AssetsOption,
) {
    let generator = run_generator(asset);
    let content = assertion::string::load(generator.path("frontend/src/pages/Home.tsx"));

    // The scaffold injects nav entries here. Without the anchor the generated
    // app is a dead end: you scaffold a resource and nothing links to it.
    assertion::string::assert_contains(&content, "scaffold:nav");
}

#[rstest]
fn no_frontend_tree_without_the_clientside_choice(
    #[values(AssetsOption::None, AssetsOption::Serverside)] asset: AssetsOption,
) {
    let generator = run_generator(asset);

    for path in [
        "frontend/vite.config.ts",
        "frontend/src/routes.tsx",
        "frontend/src/auth/Login.tsx",
    ] {
        assert!(
            !generator.path(path).exists(),
            "{path} should not be generated for a non-clientside app"
        );
    }
}

#[rstest]
fn the_frontend_build_typechecks_before_it_bundles(
    #[values(AssetsOption::Clientside, AssetsOption::Inertia)] asset: AssetsOption,
) {
    let generator = run_generator(asset);
    let content = assertion::string::load(generator.path("frontend/package.json"));

    // `vite build` transpiles with esbuild, which strips types without checking
    // them — a type error bundles cleanly and ships. CI runs this same script,
    // so without `tsc` in front of it nothing in the project typechecks the SPA
    // at all. Verified by hand: a deliberate `42 as string` fails the build at
    // `tsc` and never reaches vite.
    assertion::string::assert_contains(&content, "tsc -b && vite build");
}

/// One page from controller to component: the file the controller names has to
/// be the file that ships, and the two frontends must not mix.
#[test]
fn an_inertia_app_ships_a_worked_page() {
    let generator = run_generator(AssetsOption::Inertia);

    let controller = assertion::string::load(generator.path("src/controllers/greetings.rs"));
    let page = assertion::string::load(generator.path("frontend/src/pages/Home.tsx"));
    let routes = assertion::string::load(generator.path("src/routes.rs"));
    let tests = assertion::string::load(generator.path("tests/requests/greetings.rs"));
    assertion::string::assert_contains(&controller, r#""Home""#);
    assertion::string::assert_contains(&controller, "flash_errors");
    assertion::string::assert_contains(&page, "useForm");
    assertion::string::assert_contains(&page, "errors.");
    assertion::string::assert_contains(&routes, "greetings");
    assertion::string::assert_contains(&tests, "errors");

    for spa_only in ["frontend/src/routes.tsx", "frontend/src/auth/Login.tsx"] {
        assert!(!generator.path(spa_only).exists(), "{spa_only}");
    }
    for asset in [AssetsOption::Clientside, AssetsOption::Serverside] {
        let generator = run_generator(asset);
        assert!(!generator.path("src/controllers/greetings.rs").exists());
        assert!(!generator.path("tests/requests/greetings.rs").exists());
    }
}

/// The signed-in user is a prop of every page, added in one place. An app
/// without a database has no user, and its pages take `Inertia` itself.
#[rstest]
fn an_inertia_app_with_users_shares_the_signed_in_one(#[values(true, false)] auth: bool) {
    let generator = TestGenerator::generate(settings::Settings::from_wizard(
        "test-app",
        &wizard::Selections {
            db: if auth {
                DBOption::Sqlite
            } else {
                DBOption::None
            },
            background: BackgroundOption::Async,
            asset: AssetsOption::Inertia,
        },
        OS::Linux,
    ));

    let read = |path: &str| assertion::string::load(generator.path(path));
    assert_eq!(generator.path("src/inertia.rs").exists(), auth);
    assert_eq!(read("src/lib.rs").contains("pub mod inertia;"), auth);
    assert_eq!(
        read("src/controllers/greetings.rs").contains("AppInertia(inertia): AppInertia"),
        auth
    );
    let types = read("frontend/src/types.ts");
    assert!(types.contains("flashDataType"), "{types}");
    assert_eq!(types.contains("sharedPageProps"), auth, "{types}");
}
