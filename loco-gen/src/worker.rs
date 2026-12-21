//! `cargo loco generate worker <name>`: a `BackgroundWorker` for an app.
//!
//! Renders `src/workers/<name>.rs` and its test. An app made before workers
//! moved to jobs has `src/workers/` and `fn connect_workers` already; a newer
//! one has neither, so they are created here before the templates inject
//! into them.

use std::{fs, path::Path};

use serde_json::json;

use super::{AppInfo, GenerateResults, Result};
use crate::{
    job::{create_missing, indent_of},
    RRgen,
};

/// Generates a worker named `name`.
///
/// # Errors
///
/// When a file cannot be read or written, or the template fails to render.
pub fn generate(rrgen: &RRgen, name: &str, appinfo: &AppInfo) -> Result<GenerateResults> {
    let root = &appinfo.working_dir;
    let created = create_missing(&[
        (root.join("src").join("workers").join("mod.rs"), ""),
        (root.join("tests").join("workers").join("mod.rs"), ""),
        (root.join("tests").join("mod.rs"), ""),
    ])?;

    let app_rs = root.join("src").join("app.rs");
    let original = fs::read_to_string(&app_rs).ok();
    if let Some(updated) = original.as_deref().and_then(add_connect_workers) {
        fs::write(&app_rs, updated)?;
    }

    let vars = json!({
        "name": name,
        "pkg_name": appinfo.app_name,
        "needs_worker_process": crate::needs_worker_process(root),
    });
    crate::render_template(rrgen, Path::new("worker"), &vars).inspect_err(|_| {
        for path in &created {
            let _ = fs::remove_file(path);
        }
        if let Some(original) = &original {
            let _ = fs::write(&app_rs, original);
        }
    })
}

/// Adds an empty `connect_workers` to the `Hooks` impl, for the template to
/// register the worker in, and imports `BackgroundWorker` for it. `None` when it is already there or there is no
/// `impl Hooks`.
fn add_connect_workers(content: &str) -> Option<String> {
    if content.contains("fn connect_workers") {
        return None;
    }
    let mut lines: Vec<String> = content.lines().map(str::to_string).collect();
    let at = lines.iter().position(|l| l.contains("impl Hooks for "))?;
    let indent = format!("{}    ", indent_of(&lines[at]));
    let method = [
        format!(
            "{indent}async fn connect_workers(ctx: &AppContext, queue: &loco_rs::bgworker::Queue) -> Result<()> {{"
        ),
        format!("{indent}    Ok(())"),
        format!("{indent}}}"),
        String::new(),
    ];
    for (i, line) in method.into_iter().enumerate() {
        lines.insert(at + 1 + i, line);
    }
    // `Worker::build` is a trait method: the registration needs the trait.
    if !content.contains("BackgroundWorker") {
        lines.insert(0, "use loco_rs::bgworker::BackgroundWorker;".to_string());
    }
    let mut out = lines.join("\n");
    if content.ends_with('\n') {
        out.push('\n');
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adds_connect_workers_once() {
        let app =
            "impl Hooks for App {\n    fn app_name() -> &'static str {\n        \"x\"\n    }\n}\n";
        let updated = add_connect_workers(app).unwrap();
        assert!(updated.starts_with(
            "use loco_rs::bgworker::BackgroundWorker;\nimpl Hooks for App {\n    async fn connect_workers(ctx: &AppContext, queue: &loco_rs::bgworker::Queue) -> Result<()> {\n        Ok(())\n    }\n\n    fn app_name()"
        ));
        assert_eq!(add_connect_workers(&updated), None);
        assert_eq!(add_connect_workers("fn main() {}\n"), None);
    }
}
