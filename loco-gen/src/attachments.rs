//! `cargo loco generate attachments` (Rails `active_storage:install`): the
//! migration for the two attachment tables, and the routes that serve files.

use std::{fs, path::Path};

use serde_json::json;

use super::{AppInfo, GenerateResults, Result};
use crate::RRgen;

const ROUTE: &str = "loco_rs::attachments::routes(routes);";

/// Generates the migration and draws the serving routes in `src/routes.rs`.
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

    let routes = appinfo.working_dir.join("src/routes.rs");
    let message = match fs::read_to_string(&routes) {
        Ok(source) if source.contains("attachments::routes(") => None,
        Ok(source) => match draw(&source) {
            Some(updated) => {
                fs::write(routes, updated)?;
                Some("Attachment routes added to `src/routes.rs`.".to_string())
            }
            None => Some(draw_by_hand()),
        },
        Err(_) => Some(draw_by_hand()),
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

fn draw_by_hand() -> String {
    format!("Draw the routes that serve files in `Hooks::routes`: `{ROUTE}`")
}

/// Adds the call at the top of `fn draw`, `None` without one.
fn draw(source: &str) -> Option<String> {
    // The line that opens the body of `draw(routes: &mut RouteSet)`.
    let at = source.find("fn draw(routes:")?;
    let end = at + source[at..].find('\n')?;
    if !source[at..end].trim_end().ends_with('{') {
        return None;
    }
    let (head, tail) = source.split_at(end + 1);
    Some(format!("{head}    {ROUTE}\n{tail}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn draws_at_the_top_of_draw() {
        let source = "pub fn draw(routes: &mut RouteSet) {\n    routes.root(a);\n}\n";
        assert_eq!(
            draw(source).unwrap(),
            "pub fn draw(routes: &mut RouteSet) {\n    loco_rs::attachments::routes(routes);\n    routes.root(a);\n}\n"
        );
        assert!(draw("pub fn draw(routes: &mut RouteSet)\n{\n}\n").is_none());
        assert!(draw("fn main() {}\n").is_none());
    }
}
