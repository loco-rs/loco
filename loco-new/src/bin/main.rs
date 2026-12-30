use std::{
    env,
    path::{Path, PathBuf},
    process::{exit, Command},
    sync::Arc,
};

use clap::{Parser, Subcommand};
use duct::cmd;
use loco::{
    generator::{executer, extract_default_template, Generator},
    settings::Settings,
    wizard, Result, OS,
};
use tracing::level_filters::LevelFilter;
use tracing_subscriber::EnvFilter;

#[derive(Parser)]
#[command(author, version, about, long_about = None)]
#[command(propagate_version = true)]
struct Cli {
    #[arg(global = true, short, long, value_enum, default_value = "ERROR")]
    /// Verbosity level
    log: LevelFilter,

    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Create a new Loco app
    New {
        /// App name, after the folder to put it in if it has one: `blog`,
        /// `apps/blog`
        #[arg(value_name = "NAME", conflicts_with = "name")]
        app: Option<PathBuf>,

        /// Local path to generate into
        #[arg(short, long, default_value = ".")]
        path: PathBuf,

        /// App name; the same as `loco new <NAME>`
        #[arg(short, long)]
        name: Option<String>,

        /// DB Provider
        #[arg(long)]
        db: Option<wizard::DBOption>,

        /// Background worker configuration
        #[arg(long)]
        bg: Option<wizard::BackgroundOption>,

        /// Assets serving configuration
        #[arg(long)]
        assets: Option<wizard::AssetsOption>,

        /// Embed static assets into the binary (serverside apps only)
        #[arg(long)]
        embedded_assets: bool,

        /// Write `config/deploy.yml` to deploy with Kamal
        #[arg(long)]
        kamal: bool,

        /// Create the starter in target git repository
        #[arg(short, long)]
        allow_in_git_repo: bool,

        /// Create a Unix (linux, mac) or Windows optimized starter
        #[arg(long, default_value = DEFAULT_OS)]
        os: OS,
    },
}

#[cfg(unix)]
const DEFAULT_OS: &str = "linux";
#[cfg(not(unix))]
const DEFAULT_OS: &str = "windows";

#[cfg(unix)]
fn make_executable(path: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755))
}

/// Windows has no executable bit; the Dockerfile sets it in the image.
#[cfg(not(unix))]
#[allow(clippy::unnecessary_wraps)]
fn make_executable(_path: &Path) -> std::io::Result<()> {
    Ok(())
}

/// Copy the generated app from its temporary directory to `to`, and tidy it up.
fn move_into_place(from: &Path, to: &Path) -> Result<()> {
    std::fs::create_dir_all(to)?;
    let copy_options = fs_extra::dir::CopyOptions::new().content_only(true);
    fs_extra::dir::copy(from, to, &copy_options)?;
    make_executable(&to.join("bin").join("docker-entrypoint"))?;
    tracing::debug!("loco template app generated successfully",);
    if let Err(err) = cmd!("cargo", "fmt")
        .dir(to)
        .stdout_null()
        .stderr_null()
        .run()
    {
        tracing::debug!(dir = %to.display(), err = %err,"failed to run 'cargo fmt'");
    }
    Ok(())
}

/// `apps/blog` below `path`: the folder and the name.
fn split_app(path: &Path, app: &Path) -> (PathBuf, Option<String>) {
    let folder = app.parent().map_or_else(PathBuf::new, Path::to_path_buf);
    let name = app.file_name().unwrap_or_default();
    // `join` of nothing would end the path with a slash.
    let folder = if folder.as_os_str().is_empty() {
        path.to_path_buf()
    } else {
        path.join(folder)
    };
    (folder, Some(name.to_string_lossy().into_owned()))
}

fn main() {
    if let Err(err) = run() {
        CmdExit::error_with_message(err.to_string()).exit();
    }
}

#[allow(clippy::cognitive_complexity)]
fn run() -> Result<()> {
    let cli = Cli::parse();
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::builder()
                .with_default_directive(cli.log.into())
                .from_env_lossy(),
        )
        .init();

    let res = match cli.command {
        Commands::New {
            app,
            path,
            db,
            bg,
            assets,
            embedded_assets,
            kamal,
            name,
            allow_in_git_repo,
            os,
        } => {
            tracing::debug!(path = ?path, db = ?db, bg=?bg, assets=?assets,name=?name, allow_in_git_repo=allow_in_git_repo, os=?os, "CLI options");
            let (path, name) = match app {
                Some(app) => split_app(&path, &app),
                None => (path, name),
            };
            if !allow_in_git_repo && is_a_git_repo(path.as_path()).unwrap_or(false) {
                tracing::debug!("the target directory is a Git repository");
                wizard::warn_if_in_git_repo()?;
            }

            let app_name = wizard::app_name(name)?;

            let folder = path.canonicalize().map_err(|err| {
                loco::Error::msg(format!("cannot use the folder '{}': {err}", path.display()))
            })?;
            let to: PathBuf = folder.join(&app_name);

            if to.exists() {
                CmdExit::error_with_message(format!(
                    "The specified path '{}' already exist",
                    to.display()
                ))
            } else {
                tracing::debug!(dir = %to.display(), "creating application directory");
                let temp_to = tree_fs::TreeBuilder::default().create()?;

                let args = wizard::ArgsPlaceholder {
                    db,
                    bg,
                    assets,
                    embedded_assets,
                };
                let user_selection = wizard::start(&args)?;
                let embedded_assets = wizard::select_embedded_assets(&args, &user_selection.asset)?;

                let generator_tmp_folder = extract_default_template()?;
                tracing::debug!(
                    dir = %generator_tmp_folder.root.display(),
                    "temporary template folder created",

                );

                let executor = executer::FileSystem::new(
                    generator_tmp_folder.root.as_path(),
                    temp_to.root.as_path(),
                );

                let mut settings =
                    Settings::from_wizard_checked(&app_name, &user_selection, os, embedded_assets)?;
                settings.kamal = kamal;

                if let Ok(path) = env::var("LOCO_DEV_MODE_PATH") {
                    println!("⚠️ NOTICE: working in dev mode, pointing to local Loco on '{path}'");
                }

                let res = match Generator::new(Arc::new(executor), settings).run() {
                    Ok(()) => {
                        move_into_place(&temp_to.root, &to)?;
                        CmdExit::ok_with_message(format!(
                            "\n🚂 Loco app generated successfully in:\n{}\n\n{}",
                            to.display(),
                            user_selection
                                .message()
                                .iter()
                                .map(|m| format!("- {m}"))
                                .collect::<Vec<_>>()
                                .join("\n")
                        ))
                    }
                    Err(err) => {
                        tracing::error!(error = %err, args = format!("{args:?}"), "app generation failed due to template error.");
                        CmdExit::error_with_message("generate template failed")
                    }
                };

                if let Err(err) = std::fs::remove_dir_all(&generator_tmp_folder.root) {
                    tracing::warn!(
                        error = %err,
                        dir = %generator_tmp_folder.root.display(),
                        "failed to delete temporary generator folder"
                    );
                }
                res
            }
        }
    };

    res.exit();
    Ok(())
}

/// Check if a given path is a Git repository
///
/// # Errors
///
/// when git binary is not found or could not canonicalize the given path
pub fn is_a_git_repo(destination_path: &Path) -> Result<bool> {
    let destination_path = destination_path.canonicalize()?;
    match Command::new("git")
        .arg("-C")
        .arg(destination_path)
        .arg("rev-parse")
        .arg("--is-inside-work-tree")
        .output()
    {
        Ok(output) => {
            if output.status.success() {
                Ok(true)
            } else {
                Ok(false)
            }
        }
        Err(err) => {
            tracing::debug!(error = err.to_string(), "git not found");
            Ok(false)
        }
    }
}

#[derive(Debug)]
pub struct CmdExit {
    pub code: i32,
    pub message: Option<String>,
}

impl CmdExit {
    #[must_use]
    pub fn error_with_message<S: Into<String>>(msg: S) -> Self {
        Self {
            code: 1,
            message: Some(format!("🙀 {}", msg.into())),
        }
    }

    #[must_use]
    pub fn ok_with_message<S: Into<String>>(msg: S) -> Self {
        Self {
            code: 0,
            message: Some(msg.into()),
        }
    }

    pub fn exit(&self) {
        if let Some(message) = &self.message {
            eprintln!("{message}");
        }

        exit(self.code);
    }
}

#[cfg(test)]
mod tests {
    use super::{split_app, Cli, Commands};
    use clap::{CommandFactory, Parser};
    use std::path::Path;

    /// `rails new blog`
    #[test]
    fn the_name_is_an_argument() {
        for (args, folder, name) in [
            (&["blog"][..], ".", "blog"),
            (&["--name", "blog"], ".", "blog"),
            (&["apps/blog"], "./apps", "blog"),
            (
                &["blog", "--path", "/srv", "--db", "sqlite"],
                "/srv",
                "blog",
            ),
            (&["/srv/blog"], "/srv", "blog"),
        ] {
            let cli = Cli::try_parse_from(["loco", "new"].iter().chain(args))
                .unwrap_or_else(|err| panic!("{args:?}: {err}"));
            let Commands::New {
                app,
                path,
                name: named,
                ..
            } = cli.command;
            let (path, named) = match app {
                Some(app) => split_app(&path, &app),
                None => (path, named),
            };
            assert_eq!(path, Path::new(folder), "{args:?}");
            assert_eq!(named.as_deref(), Some(name), "{args:?}");
        }
        assert!(Cli::try_parse_from(["loco", "new", "blog", "--name", "shop"]).is_err());
    }

    /// Clap only validates the command tree when it is built. Without this, a
    /// duplicated long flag or a conflicting short reaches users as a runtime
    /// panic the first time they run `loco`.
    #[test]
    fn command_tree_is_well_formed() {
        Cli::command().debug_assert();
    }

    /// The skill shows how to run `loco new`: every such line has to parse.
    #[test]
    fn the_skill_names_a_command_line_that_exists() {
        let page = include_str!("../../base_template/.claude/skills/loco/starter-app.md");
        let lines: Vec<_> = page
            .lines()
            .filter(|line| line.starts_with("loco new "))
            .collect();
        assert!(!lines.is_empty(), "no `loco new` line in starter-app.md");
        for line in lines {
            if let Err(error) = Cli::try_parse_from(line.split_whitespace()) {
                panic!("{line}: {error}");
            }
        }
        for flag in ["db", "bg", "assets", "embedded-assets", "name"] {
            assert!(
                Cli::command()
                    .find_subcommand("new")
                    .is_some_and(|new| new.get_arguments().any(|arg| arg.get_long() == Some(flag))),
                "`loco new` has no --{flag}"
            );
        }
    }
}
