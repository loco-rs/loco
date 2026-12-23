//! `cargo loco generate authentication`: sign-in with an email address and a
//! password, as Rails 8's generator.
//!
//! Renders the `User` and `Session` models, their migration, the `sessions`
//! and `passwords` controllers, the mailer and its job, and request tests, then edits the
//! config (`auth.session`, `auth.strategies`) and the `loco-rs` features. An
//! app that renders views or Inertia pages gets forms and a cookie; any other
//! app a JSON API that answers a token.

use std::{
    fs,
    path::{Path, PathBuf},
};

use serde_json::json;

use super::{AppInfo, Error, GenerateResults, Result};
use crate::{
    oauth::{enable_feature, ensure_session, Edit, ENVIRONMENTS},
    scaffold::ensure_requests_module,
    RRgen,
};

/// Files whose presence means the app already has users.
const TAKEN: [&str; 3] = [
    "src/models/user.rs",
    "src/models/users.rs",
    "src/models/session.rs",
];

/// What this generator writes, and a starter with sign-in has.
const SIGN_IN: [&str; 4] = [
    "src/models/user.rs",
    "src/models/session.rs",
    "src/controllers/sessions.rs",
    "src/controllers/passwords.rs",
];

/// Generates authentication.
///
/// # Errors
///
/// When the app has no database or already has a user model, or a file cannot
/// be read or written.
pub fn generate(rrgen: &RRgen, appinfo: &AppInfo) -> Result<GenerateResults> {
    let root = &appinfo.working_dir;
    if !rrgen.exists("src/migrations/mod.rs") {
        return Err(Error::Message(
            "authentication needs a database: there is no src/migrations/mod.rs".to_string(),
        ));
    }
    if !rrgen.exists("src/routes.rs") {
        return Err(Error::Message(
            "there is no src/routes.rs to draw the sign-in routes in; add one with \
             `pub fn draw(routes: &mut RouteSet)` and call it from `Hooks::routes`"
                .to_string(),
        ));
    }
    if SIGN_IN.iter().all(|file| rrgen.exists(file)) {
        return Err(Error::Message(
            "this app already has sign-in; nothing was generated. Its users are in \
             src/models/user.rs, their sessions in src/models/session.rs, and the pages or \
             endpoints in src/controllers/sessions.rs and src/controllers/passwords.rs"
                .to_string(),
        ));
    }
    if let Some(taken) = TAKEN.iter().find(|file| rrgen.exists(file)) {
        return Err(Error::Message(format!(
            "`{taken}` already exists; nothing was generated. Move your users aside first, or \
             add `#[has_secure_password]` to the model you have"
        )));
    }

    // Forms are Inertia pages, or templates the view engine initializer
    // renders; without either there is nothing to show a form with.
    let inertia = crate::is_inertia(root);
    let html = inertia || rrgen.exists("src/initializers/view_engine.rs");
    let mut writes = plan_config(root, html)?;
    let mut messages = Vec::new();
    plan_features(root, &mut writes, &mut messages);

    for module in ["models", "mailers", "jobs", "controllers"] {
        ensure_module(root, module)?;
    }
    ensure_requests_module(rrgen, appinfo)?;

    let vars = json!({
        "pkg_name": appinfo.app_name,
        "ts": crate::migration::next_timestamp(root),
        "html": html,
        "lists_models": crate::model::lists_models(root),
    });
    let mut results = crate::render_template(rrgen, Path::new("authentication/common"), &vars)?;
    let kind = if inertia {
        "inertia"
    } else if html {
        "html"
    } else {
        "api"
    };
    let shaped = crate::render_template(rrgen, &Path::new("authentication").join(kind), &vars)?;
    results.rrgen.extend(shaped.rrgen);
    results.local_templates.extend(shaped.local_templates);
    for (path, content) in writes {
        fs::write(path, content)?;
    }
    messages.extend(crate::job::register_in_app(
        root,
        "password_reset_job",
        "PasswordResetJob",
    )?);

    messages.push(
        "Every route now needs a signed-in user. Open the public ones with \
         `.allow_unauthenticated(|routes| ..)`."
            .to_string(),
    );
    results.rrgen.extend(
        messages
            .into_iter()
            .map(|message| crate::GenResult::Generated {
                message: Some(message),
            }),
    );
    Ok(results)
}

/// The config files with `auth.session` and the strategies in them.
fn plan_config(root: &Path, html: bool) -> Result<Vec<(PathBuf, String)>> {
    let (strategies, sign_in_path) = if html {
        ("session", Some("/session/new"))
    } else {
        ("jwt", None)
    };
    let mut writes = Vec::new();
    for env in ENVIRONMENTS {
        let path = root.join("config").join(format!("{env}.yaml"));
        if let Ok(content) = fs::read_to_string(&path) {
            let updated = ensure_session(&content, env, strategies, sign_in_path);
            writes.push((path, updated));
        }
    }
    if writes.is_empty() {
        return Err(Error::Message(
            "no config/{development,test,production}.yaml found; run this from the app root"
                .to_string(),
        ));
    }
    Ok(writes)
}

fn plan_features(root: &Path, writes: &mut Vec<(PathBuf, String)>, messages: &mut Vec<String>) {
    let cargo_toml = root.join("Cargo.toml");
    let Ok(mut content) = fs::read_to_string(&cargo_toml) else {
        return;
    };
    let mut changed = false;
    for feature in ["auth", "mailer"] {
        match enable_feature(&content, feature) {
            Some(Edit::Changed(updated)) => {
                content = updated;
                changed = true;
            }
            Some(Edit::Unchanged) => {}
            None => messages.push(format!(
                "Enable the `{feature}` feature on `loco-rs` in Cargo.toml: \
                 loco-rs = {{ ..., features = [\"{feature}\"] }}"
            )),
        }
    }
    if changed {
        writes.push((cargo_toml, content));
    }
}

/// `src/<module>/mod.rs`, and the line in `src/lib.rs` that declares it.
fn ensure_module(root: &Path, module: &str) -> Result<()> {
    let file = root.join("src").join(module).join("mod.rs");
    if !file.exists() {
        if let Some(dir) = file.parent() {
            fs::create_dir_all(dir)?;
        }
        fs::write(&file, "")?;
    }
    let lib = root.join("src/lib.rs");
    let declaration = format!("pub mod {module};");
    if let Ok(src) = fs::read_to_string(&lib)
        && !src.lines().any(|line| line.trim() == declaration)
    {
        let sep = if src.is_empty() || src.ends_with('\n') {
            ""
        } else {
            "\n"
        };
        fs::write(&lib, format!("{src}{sep}{declaration}\n"))?;
    }
    Ok(())
}
