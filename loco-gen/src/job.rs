//! `cargo loco generate job <name>`: a background job for an app.
//!
//! Renders `src/jobs/<name>_job.rs` and its test, then does what a template
//! cannot: create `src/jobs/mod.rs` and `tests/jobs/mod.rs` on first use, and
//! register the job in `Hooks::jobs` in `src/app.rs`, adding that method when
//! the app does not have it yet.

use std::{
    fs,
    path::{Path, PathBuf},
};

use heck::{ToSnakeCase, ToUpperCamelCase};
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
    let root = &appinfo.working_dir;
    let module_name = module_name(name);

    // The templates inject into both `mod.rs` files, so they must exist
    // first. Created here and removed again if rendering fails, so a failed
    // run leaves nothing behind.
    let created = create_missing(&[
        (
            root.join("src").join("jobs").join("mod.rs"),
            "//! Background jobs: `cargo loco generate job <name>`.\n",
        ),
        (root.join("tests").join("jobs").join("mod.rs"), ""),
        (root.join("tests").join("mod.rs"), ""),
    ])?;
    let vars = json!({
        "name": module_name,
        "pkg_name": appinfo.app_name,
        "needs_worker_process": crate::needs_worker_process(root),
    });
    let mut results = match crate::render_template(rrgen, Path::new("job"), &vars) {
        Ok(results) => results,
        Err(err) => {
            for path in created {
                let _ = fs::remove_file(path);
            }
            return Err(err);
        }
    };

    if let Some(message) = register_in_app(root, &module_name)? {
        results.rrgen.push(crate::GenResult::Generated {
            message: Some(message),
        });
    }
    Ok(results)
}

/// Registers the job of `src/jobs/<module_name>.rs` in `Hooks::jobs`. What to
/// tell the user when `src/app.rs` has no place for it.
pub fn register_in_app(root: &Path, module_name: &str) -> Result<Option<String>> {
    let app_rs = root.join("src").join("app.rs");
    let struct_name = module_name.to_upper_camel_case();
    let registration = format!("jobs.register::<crate::jobs::{module_name}::{struct_name}>();");
    Ok(match fs::read_to_string(&app_rs) {
        Ok(content) => match register(&content, &registration) {
            Some(updated) => {
                fs::write(&app_rs, updated)?;
                None
            }
            None if content.contains(&registration) => None,
            None => Some(format!(
                "Register the job in `Hooks::jobs` in src/app.rs: {registration}"
            )),
        },
        Err(_) => Some(format!(
            "Register the job in `Hooks::jobs` in src/app.rs: {registration}"
        )),
    })
}

/// Writes each file in `files` that does not exist yet with its initial
/// content, creating its directory, and returns the ones it wrote.
pub fn create_missing(files: &[(PathBuf, &str)]) -> Result<Vec<PathBuf>> {
    let mut created = vec![];
    for (path, content) in files {
        if !path.exists() {
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent)?;
            }
            fs::write(path, content)?;
            created.push(path.clone());
        }
    }
    Ok(created)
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

/// Adds `registration` to `fn jobs` in the `Hooks` impl, adding the method
/// when there is none. `None` when it is already there or there is no
/// `impl Hooks` to add it to.
fn register(content: &str, registration: &str) -> Option<String> {
    if content.contains(registration) {
        return None;
    }
    let mut lines: Vec<String> = content.lines().map(str::to_string).collect();
    if let Some(at) = lines
        .iter()
        .position(|l| l.trim_start().starts_with("fn jobs("))
    {
        let indent = indent_of(&lines[at]).to_string();
        let body = format!("{indent}    {registration}");
        let line = lines[at].trim_end().to_string();
        if let Some(head) = line.strip_suffix("{}") {
            // `fn jobs(_jobs: &mut Jobs) {}`: open it up and use the argument.
            let head = head.replacen("(_jobs", "(jobs", 1);
            lines[at] = format!("{head}{{");
            lines.insert(at + 1, body);
            lines.insert(at + 2, format!("{indent}}}"));
        } else {
            lines[at] = line.replacen("(_jobs", "(jobs", 1);
            lines.insert(at + 1, body);
        }
    } else {
        let at = lines.iter().position(|l| l.contains("impl Hooks for "))?;
        let indent = format!("{}    ", indent_of(&lines[at]));
        let method = [
            format!("{indent}fn jobs(jobs: &mut loco_rs::jobs::Jobs) {{"),
            format!("{indent}    {registration}"),
            format!("{indent}}}"),
            String::new(),
        ];
        for (i, line) in method.into_iter().enumerate() {
            lines.insert(at + 1 + i, line);
        }
    }
    let mut out = lines.join("\n");
    if content.ends_with('\n') {
        out.push('\n');
    }
    Some(out)
}

pub fn indent_of(line: &str) -> &str {
    &line[..line.len() - line.trim_start().len()]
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

    #[test]
    fn registers_in_an_existing_method() {
        let app = "impl Hooks for App {\n    fn jobs(jobs: &mut Jobs) {\n        jobs.register::<A>();\n    }\n}\n";
        let out = register(app, "jobs.register::<B>();").unwrap();
        assert_eq!(
            out,
            "impl Hooks for App {\n    fn jobs(jobs: &mut Jobs) {\n        jobs.register::<B>();\n        jobs.register::<A>();\n    }\n}\n"
        );
        assert_eq!(register(&out, "jobs.register::<B>();"), None);
    }

    #[test]
    fn opens_an_empty_method() {
        let app = "impl Hooks for App {\n    fn jobs(_jobs: &mut Jobs) {}\n}\n";
        let out = register(app, "jobs.register::<B>();").unwrap();
        assert_eq!(
            out,
            "impl Hooks for App {\n    fn jobs(jobs: &mut Jobs) {\n        jobs.register::<B>();\n    }\n}\n"
        );
    }

    #[test]
    fn adds_the_method_when_missing() {
        let app =
            "impl Hooks for App {\n    fn app_name() -> &'static str {\n        \"x\"\n    }\n}\n";
        let out = register(app, "jobs.register::<B>();").unwrap();
        assert!(out.contains(
            "impl Hooks for App {\n    fn jobs(jobs: &mut loco_rs::jobs::Jobs) {\n        jobs.register::<B>();\n    }\n\n    fn app_name()"
        ));
        assert_eq!(register("fn main() {}\n", "jobs.register::<B>();"), None);
    }
}
