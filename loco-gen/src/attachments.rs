//! `cargo loco generate attachments` (Rails `active_storage:install`): the
//! migration for the two attachment tables, and the route that serves files.

use std::{fs, path::Path};

use serde_json::json;

use super::{AppInfo, GenerateResults, Result};
use crate::RRgen;

const ROUTE: &str = "loco_rs::attachments::routes()";

/// Generates the migration and mounts the serving route in `src/app.rs`.
///
/// # Errors
///
/// When a file cannot be read or written.
pub fn generate(rrgen: &RRgen, appinfo: &AppInfo) -> Result<GenerateResults> {
    let ts = crate::migration::next_timestamp(&appinfo.working_dir);
    let mut results = crate::render_template(
        rrgen,
        Path::new("attachments"),
        &json!({"ts": ts, "pkg_name": appinfo.app_name}),
    )?;

    let app = appinfo.working_dir.join("src/app.rs");
    let message = match fs::read_to_string(&app) {
        Ok(source) if source.contains(ROUTE) => None,
        Ok(source) => match mount(&source) {
            Some(updated) => {
                fs::write(app, updated)?;
                Some("Attachment routes added to `src/app.rs`.".to_string())
            }
            None => Some(mount_by_hand()),
        },
        Err(_) => Some(mount_by_hand()),
    };
    results.rrgen.extend(
        message
            .into_iter()
            .map(|message| crate::GenResult::Generated {
                message: Some(message),
            }),
    );
    Ok(results)
}

fn mount_by_hand() -> String {
    format!("Mount the route that serves files in `Hooks::routes`: `.add_route({ROUTE})`.")
}

/// Adds the route after the `AppRoutes::..` line, `None` without one.
fn mount(source: &str) -> Option<String> {
    let at = source.find("AppRoutes::")?;
    let end = at + source[at..].find('\n')?;
    // Only after a line that is a whole call: not a finished statement
    // (`..empty();`), not arguments that continue, not a comment.
    let start = source[..at].rfind('\n').map_or(0, |n| n + 1);
    let line = source[start..end].split("//").next().unwrap_or("").trim();
    let balanced = line.matches('(').count() == line.matches(')').count();
    if !(balanced && line.contains("AppRoutes::") && line.ends_with(')')) {
        return None;
    }
    let (head, tail) = source.split_at(end + 1);
    Some(format!("{head}            .add_route({ROUTE})\n{tail}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mounts_after_the_app_routes_line() {
        let source = "fn routes() -> AppRoutes {\n        AppRoutes::with_default_routes()\n            .add_route(a())\n    }\n";
        let mounted = mount(source).unwrap();
        assert!(mounted.contains(
            "AppRoutes::with_default_routes()\n            .add_route(loco_rs::attachments::routes())\n"
        ));
        assert!(mount("let r = AppRoutes::empty();\n").is_none());
        assert!(mount("AppRoutes::empty().add_route(\n").is_none());
        assert!(mount("// see AppRoutes::empty()\n").is_none());
        assert!(mount("fn main() {}\n").is_none());
    }
}
