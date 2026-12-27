//! `cargo loco generate authentication`: sign-in with an email address and a
//! password, as Rails 8's generator.
//!
//! Renders the `User` and `Session` models, their migration, the `sessions`
//! and `passwords` controllers, the mailer and its job, and request tests, then edits the
//! config (`auth.session`, `auth.strategies`, `auth.jwt` for an API) and the `loco-rs` features. An
//! app that renders views or Inertia pages gets forms and a cookie; any other
//! app a JSON API that answers a token.

use std::path::{Path, PathBuf};

use serde_json::json;

use super::{AppInfo, Error, GenerateResults, Result};
use crate::{
    files,
    oauth::{ensure_jwt, ensure_session, plan_features, ENVIRONMENTS},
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
        return Err(Error::AppNotReady(
            "authentication needs a database: there is no src/migrations/mod.rs".to_string(),
        ));
    }
    if !rrgen.exists("src/routes.rs") {
        return Err(Error::AppNotReady(
            "there is no src/routes.rs to draw the sign-in routes in; add one with \
             `pub fn draw(routes: &mut RouteSet)` and call it from `Hooks::routes`"
                .to_string(),
        ));
    }
    if SIGN_IN.iter().all(|file| rrgen.exists(file)) {
        return Err(Error::Exists(
            "this app already has sign-in; nothing was generated. Its users are in \
             src/models/user.rs, their sessions in src/models/session.rs, and the pages or \
             endpoints in src/controllers/sessions.rs and src/controllers/passwords.rs"
                .to_string(),
        ));
    }
    if let Some(taken) = TAKEN.iter().find(|file| rrgen.exists(file)) {
        return Err(Error::Exists(format!(
            "`{taken}` already exists; nothing was generated. Move your users aside first, or \
             add `#[has_secure_password]` to the model you have"
        )));
    }

    // Forms are Inertia pages, or templates the view engine initializer
    // renders; without either there is nothing to show a form with.
    let inertia = crate::is_inertia(root);
    let html = inertia || rrgen.exists("src/initializers/view_engine.rs");
    let mut writes = plan_config(root, html)?;
    let (cargo_toml, mut messages) =
        plan_features(root, &["auth", "mailer"], &["auth", "mailer"], true);
    writes.extend(cargo_toml);

    let vars = json!({
        "pkg_name": appinfo.app_name,
        "ts": crate::migration::next_timestamp(root),
        "html": html,
        "lists_models": crate::model::lists_models(rrgen),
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
        files::write(&path, content)?;
    }
    messages.push(if html {
        "Production reads SESSION_SECRET; make one with `openssl rand -hex 64`.".to_string()
    } else {
        "Production reads SESSION_SECRET and JWT_SECRET; make each with `openssl rand -hex 64`."
            .to_string()
    });
    messages.push(
        "Every route now needs a signed-in user, `/` too: tests that request one without \
         signing in now get a 401 or the sign-in page. Open the public ones with \
         `routes.allow_unauthenticated(|routes| ..)`."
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

/// The config files with `auth.session`, the strategies and, for an API, the
/// `auth.jwt` that signs its tokens.
fn plan_config(root: &Path, html: bool) -> Result<Vec<(PathBuf, String)>> {
    let (strategies, sign_in_path) = if html {
        ("session", Some("/session/new"))
    } else {
        ("jwt", None)
    };
    let mut writes = Vec::new();
    for env in ENVIRONMENTS {
        let path = root.join("config").join(format!("{env}.yaml"));
        if let Ok(content) = files::read_to_string(&path) {
            let mut updated = ensure_session(&content, env, strategies, sign_in_path);
            if !html {
                updated = ensure_jwt(&updated, env).unwrap_or(updated);
            }
            writes.push((path, updated));
        }
    }
    if writes.is_empty() {
        return Err(Error::AppNotReady(
            "no config/{development,test,production}.yaml found; run this from the app root"
                .to_string(),
        ));
    }
    Ok(writes)
}
