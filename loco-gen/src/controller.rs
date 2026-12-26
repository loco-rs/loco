use super::{AppInfo, GenerateResults, Result};
use crate as r#gen;
use crate::RRgen;
use heck::ToSnakeCase;
use serde_json::json;
use std::path::Path;

/// A JSON controller, its routes and a request test. `actions` names the
/// handlers to stub out.
///
/// In an app with authentication the routes need a signed-in user, unless
/// `auth` is off (`--no-auth`), which draws them in `allow_unauthenticated`.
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
        // An action is a function, and a function is snake case.
        let action = &action.to_snake_case();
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
    let protected = r#gen::has_authentication(rrgen);
    let vars = json!({
        "name": name,
        "actions": stubs,
        "closed": auth && protected,
        "open": !auth && protected,
        "pkg_name": appinfo.app_name,
    });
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
