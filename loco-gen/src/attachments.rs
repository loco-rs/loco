//! `cargo loco generate attachments` (Rails `active_storage:install`): the
//! migration for the two attachment tables, and the routes that serve files.

use std::path::Path;

use serde_json::json;

use super::{AppInfo, GenerateResults, Result};
use crate::RRgen;

/// Generates the migration and draws the serving routes in `src/routes.rs`.
///
/// # Errors
///
/// When there is no `fn draw` for the routes, or a file cannot be read or
/// written.
pub fn generate(rrgen: &RRgen, appinfo: &AppInfo) -> Result<GenerateResults> {
    let ts = crate::migration::next_timestamp(&appinfo.working_dir);
    crate::render_template(
        rrgen,
        Path::new("attachments"),
        &json!({"ts": ts, "pkg_name": appinfo.app_name}),
    )
}
