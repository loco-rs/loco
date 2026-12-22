use super::{AppInfo, GenerateResults, Result};
use crate as r#gen;
use crate::RRgen;
use serde_json::json;
use std::path::Path;

/// Loco 1.0 ships a single controller flavor (JSON API). `actions` names the
/// handlers to stub out in the generated controller.
///
/// `auth` adds an `auth::JWT` extractor to every generated handler. A bare
/// controller is public by default — it has nothing to protect until you write
/// the body — so this is opt-in (`--auth`), the mirror of the scaffold's
/// opt-out `--no-auth`.
pub fn generate(
    rrgen: &RRgen,
    name: &str,
    actions: &[String],
    auth: bool,
    appinfo: &AppInfo,
) -> Result<GenerateResults> {
    // `index` is always generated (the controller's collection read), so
    // naming it again must not emit it twice (E0428). Repeats of any other
    // name are dropped for the same reason.
    let mut seen = vec!["index".to_string()];
    let mut stubs = Vec::new();
    for action in actions {
        if seen.contains(action) {
            continue;
        }
        seen.push(action.clone());
        let (verb, member) = route_for(action);
        let path = if member {
            "/{id}".to_string()
        } else if is_collection_action(action) {
            "/".to_string()
        } else {
            format!("/{action}")
        };
        stubs.push(json!({
            "name": action,
            "verb": verb,
            "path": path,
            // The request the generated test sends: the member routes take an id.
            "test_path": path.replace("{id}", "1").trim_end_matches('/'),
            "member": member,
        }));
    }
    let mut vars =
        json!({"name": name, "actions": stubs, "auth": auth, "pkg_name": appinfo.app_name});
    let protected = r#gen::has_authentication(rrgen);
    vars["extractor"] = json!(auth && !protected);
    vars["closed"] = json!(auth || protected);
    r#gen::render_template(rrgen, Path::new("controller/api"), &vars)
}

/// `create` answers on the collection (`POST /api/posts`), like the scaffold.
fn is_collection_action(action: &str) -> bool {
    action == "create"
}

/// The REST route an action name implies: `(verb, takes_an_id)`.
///
/// The standard resource actions are Rails': `show`/`update`/`delete`
/// (`destroy`) act on one record, `/api/posts/{id}`; `index`/`create` on the
/// collection, `/api/posts`. Anything else is a custom GET on
/// `/api/posts/<action>`.
fn route_for(action: &str) -> (&'static str, bool) {
    match action {
        "show" => ("get", true),
        "update" => ("put", true),
        "delete" | "destroy" => ("delete", true),
        "create" => ("post", false),
        _ => ("get", false),
    }
}
