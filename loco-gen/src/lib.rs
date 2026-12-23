// this is because not using with-db renders some of the structs below unused
// TODO: should be more properly aligned with extracting out the db-related gen
// code and then feature toggling it
#![allow(dead_code)]
mod rrgen;
pub use rrgen::{set_stdout_to_stderr, GenResult, RRgen};
use serde_json::{json, Value};
#[cfg(feature = "with-db")]
mod authentication;
mod controller;
use colored::Colorize;
use std::fmt::Write;
use std::{
    fs,
    path::{Path, PathBuf},
};

#[cfg(feature = "app-update")]
pub mod app_update;
#[cfg(feature = "with-db")]
mod attachments;
pub mod column;
pub mod destroy;
#[cfg(feature = "with-db")]
mod infer;
mod inflect;
mod job;
mod mailer;
#[cfg(feature = "with-db")]
mod migration;
#[cfg(feature = "with-db")]
mod model;
mod notifier;
mod oauth;
#[cfg(feature = "with-db")]
mod scaffold;
#[cfg(feature = "with-db")]
pub mod schema;
pub mod template;
#[cfg(test)]
mod testutil;

#[derive(Debug)]
pub struct GenerateResults {
    rrgen: Vec<rrgen::GenResult>,
    local_templates: Vec<PathBuf>,
}

#[derive(thiserror::Error, Debug)]
pub enum Error {
    #[error("{0}")]
    Message(String),
    #[error("template {} not found", path.display())]
    TemplateNotFound { path: PathBuf },
    #[error(transparent)]
    RRgen(#[from] rrgen::Error),
    #[error(transparent)]
    IO(#[from] std::io::Error),
    #[error(transparent)]
    Any(#[from] Box<dyn std::error::Error + Send + Sync>),
}

impl Error {
    pub fn msg(err: impl std::error::Error + Send + Sync + 'static) -> Self {
        Self::Message(err.to_string()) //.bt()
    }
}

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, Clone)]
pub enum DeploymentKind {
    Docker {
        copy_paths: Vec<PathBuf>,
        is_client_side_rendering: bool,
    },
    Nginx {
        host: String,
        port: i32,
    },
    Lambda {
        /// Whether the app uses a database. Controls whether the generated Lambda
        /// entrypoint boots with the app's migrations.
        db: bool,
        /// Runtime asset directories to bundle into the Lambda zip, alongside
        /// the always-included `config/`. Detected from the app's config so
        /// nothing is hardcoded (e.g. `assets/` when static serving is on).
        include_paths: Vec<PathBuf>,
    },
}

#[derive(Debug)]
pub enum Component {
    #[cfg(feature = "with-db")]
    Model {
        /// Name of the thing to generate
        name: String,

        /// Whether to include timestamps (`created_at``updated_at`at columns) in the model
        with_tz: bool,

        /// Model fields, eg. title:string hits:int
        fields: Vec<(String, String)>,
    },
    #[cfg(feature = "with-db")]
    Migration {
        /// Name of the migration file
        name: String,

        /// Whether to include timestamps (`created_at`, `updated_at` columns) in the migration
        with_tz: bool,

        /// Params fields, eg. title:string hits:int
        fields: Vec<(String, String)>,
    },
    #[cfg(feature = "with-db")]
    Scaffold {
        /// Name of the thing to generate
        name: String,

        /// Whether to include timestamps (`created_at``updated_at`at columns) in the scaffold
        with_tz: bool,

        /// Model and params fields, eg. title:string hits:int
        fields: Vec<(String, String)>,

        /// Whether to also write React pages over the JSON API: set when the
        /// app has a client-side `frontend/`.
        frontend: bool,

        /// Whether the routes need a signed-in user. The CLI sets this to
        /// `false` for `--no-auth`.
        auth: bool,
    },
    Controller {
        /// Name of the thing to generate
        name: String,

        /// Action names
        actions: Vec<String>,

        /// Whether the routes need a signed-in user, in an app that has
        /// authentication. The CLI sets this to `false` for `--no-auth`.
        auth: bool,
    },
    Task {
        /// Name of the thing to generate
        name: String,
    },
    Scheduler {},
    /// The tables and route of file attachments.
    #[cfg(feature = "with-db")]
    Attachments {},
    /// A background job: `src/jobs/<name>_job.rs`, registered in `Hooks::jobs`.
    Job {
        /// Name of the thing to generate
        name: String,
    },
    Mailer {
        /// Name of the thing to generate
        name: String,
        /// The mails it sends: a method and two templates each
        actions: Vec<String>,
    },
    /// A notification type delivered to Slack, webhooks and email.
    Notifier {
        /// Name of the thing to generate
        name: String,
    },
    Data {
        /// Name of the thing to generate
        name: String,
    },
    Deployment {
        kind: DeploymentKind,
    },
    /// Sign-in with an email address and a password: users, sessions and the
    /// password reset.
    #[cfg(feature = "with-db")]
    Authentication {},
    /// OAuth sign-in for one provider (`github`, `google`, or a generic one).
    OAuth {
        /// The provider's name; also its key under `auth.oauth.providers`.
        provider: String,
    },
}

pub struct AppInfo {
    pub app_name: String,

    /// Root of the app being generated into.
    ///
    /// The same directory `RRgen` writes to, so post-generation checks look at
    /// the files that were just written rather than at the process's current
    /// directory. `RRgen::default()` resolves relative to the cwd, so a caller
    /// that uses it should pass `"."`.
    pub working_dir: PathBuf,
}

/// The host name of `server.host`, the app's public URL: no scheme, port or
/// path. An IPv6 address keeps its brackets, as nginx writes it.
fn host_name(url: &str) -> &str {
    let rest = url.split_once("://").map_or(url, |(_, rest)| rest);
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let host = authority
        .rsplit_once('@')
        .map_or(authority, |(_, host)| host);
    if host.starts_with('[') {
        host.find(']').map_or(host, |end| &host[..=end])
    } else {
        host.split_once(':').map_or(host, |(name, _)| name)
    }
}

#[must_use]
pub fn new_generator() -> RRgen {
    RRgen::default()
}

/// Generate a component
///
/// # Errors
///
/// This function will return an error if it fails
pub fn generate(rrgen: &RRgen, component: Component, appinfo: &AppInfo) -> Result<GenerateResults> {
    /*
    (1)
    XXX: remove hooks generic from child generator, materialize it here and pass it
         means each generator accepts a [component, config, context] tuple
         this will allow us to test without an app instance
    (2) proceed to test individual generators
     */
    let get_result = match component {
        #[cfg(feature = "with-db")]
        Component::Model {
            name,
            with_tz,
            fields,
        } => model::generate(rrgen, &name, with_tz, &fields, appinfo)?,
        #[cfg(feature = "with-db")]
        Component::Scaffold {
            name,
            with_tz,
            fields,
            frontend,
            auth,
        } => scaffold::generate(rrgen, &name, with_tz, &fields, frontend, auth, appinfo)?,
        #[cfg(feature = "with-db")]
        Component::Migration {
            name,
            with_tz,
            fields,
        } => migration::generate(rrgen, &name, with_tz, &fields, appinfo)?,
        Component::Controller {
            name,
            actions,
            auth,
        } => controller::generate(rrgen, &name, &actions, auth, appinfo)?,
        Component::Task { name } => {
            let vars = json!({"name": name, "pkg_name": appinfo.app_name});
            render_template(rrgen, Path::new("task"), &vars)?
        }
        #[cfg(feature = "with-db")]
        Component::Attachments {} => attachments::generate(rrgen, appinfo)?,
        Component::Scheduler {} => {
            let vars = json!({"pkg_name": appinfo.app_name});
            render_template(rrgen, Path::new("scheduler"), &vars)?
        }
        Component::Job { name } => job::generate(rrgen, &name, appinfo)?,
        Component::Mailer { name, actions } => mailer::generate(rrgen, &name, &actions, appinfo)?,
        Component::Notifier { name } => notifier::generate(rrgen, &name, appinfo)?,
        #[cfg(feature = "with-db")]
        Component::Authentication {} => authentication::generate(rrgen, appinfo)?,
        Component::OAuth { provider } => oauth::generate(rrgen, &provider, appinfo)?,
        Component::Deployment { kind } => match kind {
            DeploymentKind::Docker {
                copy_paths,
                is_client_side_rendering,
            } => {
                let vars = json!({
                    "pkg_name": appinfo.app_name,
                    "copy_paths": copy_paths,
                    "is_client_side_rendering": is_client_side_rendering,
                });
                render_template(rrgen, Path::new("deployment/docker"), &vars)?
            }
            DeploymentKind::Nginx { host, port } => {
                let vars = json!({
                    "pkg_name": appinfo.app_name,
                    "domain": host_name(&host),
                    "port": port
                });
                render_template(rrgen, Path::new("deployment/nginx"), &vars)?
            }
            DeploymentKind::Lambda { db, include_paths } => {
                // `config/` is required by every Loco app at runtime; detected
                // asset dirs (if any) follow. This becomes the cargo-lambda
                // `include` array so the zip carries everything read from disk.
                let include = std::iter::once("config".to_string())
                    .chain(include_paths.iter().map(|p| p.display().to_string()))
                    .collect::<Vec<_>>();
                let vars = json!({
                    "pkg_name": appinfo.app_name,
                    "db": db,
                    "include": include,
                });
                render_template(rrgen, Path::new("deployment/lambda"), &vars)?
            }
        },
        Component::Data { name } => {
            let vars = json!({ "name": name });
            render_template(rrgen, Path::new("data"), &vars)?
        }
    };

    #[cfg(feature = "with-db")]
    verify_migrations_registered(&appinfo.working_dir)?;

    Ok(get_result)
}

/// The words that cannot name a module. A model called by one of them keeps
/// its file under the plural.
const RESERVED: [&str; 40] = [
    "abstract", "as", "async", "await", "become", "box", "break", "const", "continue", "crate",
    "do", "dyn", "else", "enum", "extern", "false", "final", "fn", "for", "gen", "if", "impl",
    "in", "let", "loop", "macro", "match", "mod", "move", "override", "priv", "pub", "ref",
    "return", "static", "struct", "trait", "try", "type", "use",
];

/// Whether `word` cannot name a module or a variable in Rust.
pub(crate) fn is_keyword(word: &str) -> bool {
    RESERVED.contains(&word)
}

/// `src/<module>/mod.rs`, and the line in `src/lib.rs` that declares it.
pub(crate) fn ensure_module(root: &Path, module: &str) -> Result<()> {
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

/// Whether the app at `root` renders its pages with Inertia: its frontend
/// depends on an `@inertiajs` package.
#[must_use]
pub fn is_inertia(root: &Path) -> bool {
    fs::read_to_string(root.join("frontend/package.json"))
        .is_ok_and(|package| package.contains("\"@inertiajs/"))
}

/// Whether the app has what [`Component::Authentication`] writes: every route
/// is behind a sign-in there, so a generated handler does not ask for one.
pub(crate) fn has_authentication(rrgen: &RRgen) -> bool {
    let model = |name: &str, table: &str| {
        rrgen.exists(&format!("src/models/{name}.rs"))
            || rrgen.exists(&format!("src/models/{table}.rs"))
    };
    model("session", "sessions") && model("user", "users")
}

/// The migration list: the `migrations!(..)` macro call that names every
/// migration module and so decides which ones actually run.
#[cfg(feature = "with-db")]
const MIGRATIONS_LIST: &str = "src/migrations/mod.rs";

/// Anchor the generator injects the registration line above.
#[cfg(feature = "with-db")]
const MIGRATIONS_ANCHOR: &str = "inject-above";

/// Fails if a migration exists on disk but is not listed in [`MIGRATIONS_LIST`].
///
/// A migration is registered by one injection: its module name goes into the
/// `migrations!(..)` list, which also declares the `mod`. The generation that
/// is happening right now cannot get this wrong, because an injection whose
/// anchor is missing is an error.
///
/// This covers what that cannot: a registration that went missing on an earlier
/// run or by hand. The list is ordinary source, and an entry deleted from it
/// leaves no trace. The file is no longer a module, so it is not even compiled;
/// the migration never runs, the table is never created, and the failure finally
/// surfaces as an error on the first query. Checking the whole directory on
/// every generation is the cheapest place to notice.
#[cfg(feature = "with-db")]
fn verify_migrations_registered(working_dir: &Path) -> Result<()> {
    let list_path = working_dir.join(MIGRATIONS_LIST);
    // No migrations list: an app generated without a database. Nothing to check.
    let Ok(list) = fs::read_to_string(&list_path) else {
        return Ok(());
    };

    let Ok(entries) = fs::read_dir(list_path.parent().unwrap_or(working_dir)) else {
        return Ok(());
    };

    let mut unregistered = entries
        .filter_map(std::result::Result::ok)
        .filter_map(|entry| {
            let path = entry.path();
            let stem = path.file_stem()?.to_str()?;
            // Migration modules are `m<date>_<time>_<name>`; `mod.rs` and any
            // helper module are not.
            let is_migration = path.extension().is_some_and(|ext| ext == "rs")
                && stem.starts_with('m')
                && stem[1..].starts_with(|c: char| c.is_ascii_digit());
            is_migration.then(|| stem.to_string())
        })
        .filter(|module| !is_listed(&list, module))
        .collect::<Vec<_>>();

    if unregistered.is_empty() {
        return Ok(());
    }

    unregistered.sort();
    let names = unregistered
        .iter()
        .map(|module| format!("  {module},"))
        .collect::<Vec<_>>()
        .join("\n");

    Err(Error::Message(format!(
        "these migrations exist but are not listed in {MIGRATIONS_LIST}, so they will never \
         run:\n{names}\n\nAdd each name to the `migrations!` list. The generator adds it above \
         the `// {MIGRATIONS_ANCHOR}` comment. If that comment is gone, add it back: without it \
         the injection cannot find its place and the table is never created."
    )))
}

/// Whether `module` appears in the list as a whole identifier, not inside a
/// longer name and not in a comment.
#[cfg(feature = "with-db")]
fn is_listed(list: &str, module: &str) -> bool {
    list.lines().any(|line| {
        let code = line.split("//").next().unwrap_or_default();
        code.split(|c: char| !(c.is_alphanumeric() || c == '_'))
            .any(|word| word == module)
    })
}

/// Whether the app's queue runs jobs in a separate process
/// (`workers.mode: BackgroundQueue`, which is also what an app with no
/// `workers` block gets). `BackgroundAsync` and `ForegroundBlocking` run them
/// inside the server, so `start --worker` would be no use there. A config
/// that cannot be read, or a mode that is not one of the two in-process
/// names (a templated value, say), counts as needing one.
fn needs_worker_process(dir: &Path) -> bool {
    let Ok(yaml) = std::fs::read_to_string(dir.join("config/development.yaml")) else {
        return true;
    };
    worker_mode_needs_process(&yaml)
}

fn worker_mode_needs_process(yaml: &str) -> bool {
    let mode = serde_yaml::from_str::<serde_yaml::Value>(yaml)
        .ok()
        .and_then(|doc| doc.get("workers")?.get("mode")?.as_str().map(str::to_owned));
    !matches!(
        mode.as_deref().map(str::trim),
        Some("BackgroundAsync" | "ForegroundBlocking")
    )
}

#[cfg(test)]
mod worker_mode_tests {
    use super::worker_mode_needs_process as needs;

    #[test]
    fn reads_the_workers_block_not_any_mode_line() {
        assert!(needs("workers:\n  mode: BackgroundQueue\n"));
        assert!(!needs("workers:\n  mode: BackgroundAsync\n"));
        assert!(!needs("workers:\n  mode: ForegroundBlocking\n"));
        // No `workers` block: the framework default is a queue.
        assert!(needs("server:\n  port: 5150\n"));
        // A `mode:` key elsewhere is not the worker mode.
        assert!(needs(
            "logger:\n  mode: BackgroundAsync\nworkers:\n  mode: BackgroundQueue\n"
        ));
        assert!(!needs(
            "logger:\n  mode: BackgroundQueue\nworkers:\n  mode: BackgroundAsync\n"
        ));
        // A commented line is not a setting.
        assert!(needs(
            "workers:\n  # mode: BackgroundAsync\n  mode: BackgroundQueue\n"
        ));
        // A value that is not a plain name is not known to run in-process.
        assert!(needs(
            "workers:\n  mode: <%= get_env(name=\"MODE\", default=\"BackgroundAsync\") %>\n"
        ));
        assert!(needs("not: [valid"));
    }
}

fn render_template(rrgen: &RRgen, template: &Path, vars: &Value) -> Result<GenerateResults> {
    let template_files = template::collect_files_from_path(template)?;

    let mut gen_result = vec![];
    let mut local_templates = vec![];
    for template in template_files {
        let custom_template = Path::new(template::DEFAULT_LOCAL_TEMPLATE).join(template.path());

        if custom_template.exists() {
            let content = fs::read_to_string(&custom_template).inspect_err(|_err| {
                tracing::error!(custom_template = %custom_template.display(), "could not read custom template");
            })?;
            gen_result.push(rrgen.generate(&content, vars)?);
            local_templates.push(custom_template);
        } else {
            let content = template.contents_utf8().ok_or(Error::Message(format!(
                "could not get template content: {}",
                template.path().display()
            )))?;
            gen_result.push(rrgen.generate(content, vars)?);
        }
    }

    Ok(GenerateResults {
        rrgen: gen_result,
        local_templates,
    })
}

#[must_use]
pub fn collect_messages(results: &GenerateResults) -> String {
    let mut messages = String::new();

    for res in &results.rrgen {
        if let rrgen::GenResult::Generated {
            message: Some(message),
        } = res
        {
            let _ = writeln!(messages, "* {message}");
        }
    }

    if !results.local_templates.is_empty() {
        let _ = writeln!(messages);
        let _ = writeln!(
            messages,
            "{}",
            "The following templates were sourced from the local templates:".green()
        );

        for f in &results.local_templates {
            let _ = writeln!(messages, "* {}", f.display());
        }
    }
    messages
}

/// Copies template files to a specified destination directory.
///
/// This function copies files from the specified template path to the
/// destination directory. If the specified path is `/` or `.`, it copies all
/// files from the templates directory. If the path does not exist in the
/// templates, it returns an error.
///
/// # Errors
/// when could not copy the given template path
pub fn copy_template(path: &Path, to: &Path) -> Result<Vec<PathBuf>> {
    let copy_template_path = if path == Path::new("/") || path == Path::new(".") {
        None
    } else if !template::exists(path) {
        return Err(Error::TemplateNotFound {
            path: path.to_path_buf(),
        });
    } else {
        Some(path)
    };

    let copy_files = if let Some(path) = copy_template_path {
        template::collect_files_from_path(path)?
    } else {
        template::collect_files()
    };

    let mut copied_files = vec![];
    for f in copy_files {
        let copy_to = to.join(f.path());
        if copy_to.exists() {
            tracing::debug!(
                template_file = %copy_to.display(),
                "skipping copy template file. already exists"
            );
            continue;
        }
        match copy_to.parent() {
            Some(parent) => {
                fs::create_dir_all(parent)?;
            }
            None => {
                return Err(Error::Message(format!(
                    "could not get parent folder of {}",
                    copy_to.display()
                )));
            }
        }

        fs::write(&copy_to, f.contents())?;
        tracing::trace!(
            template = %copy_to.display(),
            "copy template successfully"
        );
        copied_files.push(copy_to);
    }
    Ok(copied_files)
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    #[test]
    fn test_template_not_found() {
        let tree_fs = tree_fs::TreeBuilder::default()
            .drop(true)
            .create()
            .expect("create temp file");
        let path = Path::new("nonexistent-template");

        let result = copy_template(path, tree_fs.root.as_path());
        assert!(result.is_err());
        if let Err(Error::TemplateNotFound { path: p }) = result {
            assert_eq!(p, path.to_path_buf());
        } else {
            panic!("Expected TemplateNotFound error");
        }
    }

    #[test]
    fn test_copy_template_valid_folder_template() {
        let temp_fs = tree_fs::TreeBuilder::default()
            .drop(true)
            .create()
            .expect("Failed to create temporary file system");

        let template_dir = template::tests::find_first_dir();

        let copy_result = copy_template(template_dir.path(), temp_fs.root.as_path());
        assert!(
            copy_result.is_ok(),
            "Failed to copy template from directory {:?}",
            template_dir.path()
        );

        let template_files = template::collect_files_from_path(template_dir.path())
            .expect("Failed to collect files from the template directory");

        assert!(
            !template_files.is_empty(),
            "No files found in the template directory"
        );

        for template_file in template_files {
            let copy_file_path = temp_fs.root.join(template_file.path());

            assert!(
                copy_file_path.exists(),
                "Copy file does not exist: {copy_file_path:?}"
            );

            let copy_content =
                fs::read_to_string(&copy_file_path).expect("Failed to read coped file content");

            assert_eq!(
                template_file
                    .contents_utf8()
                    .expect("Failed to get template file content"),
                copy_content,
                "Content mismatch in file: {copy_file_path:?}"
            );
        }
    }

    #[test]
    fn can_collect_messages() {
        let gen_result = GenerateResults {
            rrgen: vec![
                GenResult::Skipped,
                GenResult::Generated {
                    message: Some("test".to_string()),
                },
                GenResult::Generated {
                    message: Some("test2".to_string()),
                },
                GenResult::Generated { message: None },
            ],
            local_templates: vec![
                PathBuf::from("template").join("scheduler.t"),
                PathBuf::from("template").join("task.t"),
            ],
        };

        let re = regex::Regex::new(r"\x1b\[[0-9;]*m").unwrap();

        assert_eq!(
            re.replace_all(&collect_messages(&gen_result), ""),
            r"* test
* test2

The following templates were sourced from the local templates:
* template/scheduler.t
* template/task.t
"
        );
    }
}
