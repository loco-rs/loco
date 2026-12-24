//! `cargo loco generate job <name>`: a background job for an app.
//!
//! Renders `src/jobs/<name>_job.rs` and its test, and registers the job in
//! `Hooks::jobs` in `src/app.rs`.

use std::path::Path;

use heck::ToSnakeCase;
use serde_json::json;

use super::{AppInfo, GenerateResults, Result};
use crate::RRgen;

/// Generates a job named `name`. As Rails' `generate job`, the file and type
/// end in `_job` / `Job` whether or not the name already does.
///
/// # Errors
///
/// When a file cannot be read or written, or the template fails to render.
pub fn generate(rrgen: &RRgen, name: &str, appinfo: &AppInfo) -> Result<GenerateResults> {
    let vars = json!({
        "name": module_name(name),
        "pkg_name": appinfo.app_name,
        "needs_worker_process": crate::needs_worker_process(&appinfo.working_dir),
    });
    crate::render_template(rrgen, Path::new("job"), &vars)
}

/// `notify` and `notify_job` both give `notify_job`.
fn module_name(name: &str) -> String {
    let snake = name.to_snake_case();
    if snake == "job" || snake.ends_with("_job") {
        snake
    } else {
        format!("{snake}_job")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_end_in_job_once() {
        assert_eq!(module_name("notify_commenters"), "notify_commenters_job");
        assert_eq!(module_name("NotifyCommentersJob"), "notify_commenters_job");
        assert_eq!(module_name("job"), "job");
    }
}
