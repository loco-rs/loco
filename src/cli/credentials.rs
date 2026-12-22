//! `cargo loco credentials edit|show` and `cargo loco config show`.
//!
//! These run before the app boots: a missing credential makes the config
//! unloadable, and the thing that adds it must not need the config.

use std::path::{Path, PathBuf};

use serde_json::json;

use super::{
    output::{is_interactive, CliError},
    Reply,
};
use crate::{
    config::Config,
    credentials::{CredentialFiles, Credentials, MASTER_KEY_VAR},
    environment::Environment,
};

fn files_for(env: &Environment) -> CredentialFiles {
    CredentialFiles::new(&env.config_folder(), &env.to_string())
}

fn fail(e: &crate::Error) -> CliError {
    CliError::new("credentials_error", e.to_string())
}

/// `credentials show`: the decrypted YAML.
pub fn show(env: &Environment) -> Result<Reply, CliError> {
    let files = files_for(env);
    let yaml = files.decrypt().map_err(|e| fail(&e))?.ok_or_else(|| {
        CliError::not_found(
            "credentials_not_found",
            format!("{} does not exist", files.encrypted.display()),
        )
        .hint(format!(
            "run `cargo loco credentials edit --environment {env}`"
        ))
    })?;
    let tree: serde_yaml::Value = serde_yaml::from_str(&yaml).unwrap_or(serde_yaml::Value::Null);
    Ok(Reply {
        json: json!({ "environment": env.to_string(), "credentials": tree }),
        text: yaml.trim_end().to_string(),
    })
}

/// `credentials edit`: opens `$VISUAL`/`$EDITOR` on the decrypted file, or
/// with `from_file` (`-` for stdin) replaces it without an editor.
pub fn edit(env: &Environment, from_file: Option<&Path>, yes: bool) -> Result<Reply, CliError> {
    let files = files_for(env);
    // Nothing is created or read until the command knows it can finish.
    if from_file.is_none() && !is_interactive(yes) {
        return Err(CliError::needs_confirmation(format!(
            "`credentials edit` opens an editor on the {env} credentials"
        ))
        .hint(
            "run it in a terminal, or pass the new contents with `--from-file <yaml>` (`-` \
             for stdin)",
        ));
    }
    let input = from_file.map(read_input).transpose()?;
    let created_key = files.ensure_key().map_err(|e| fail(&e))?;
    if created_key {
        ignore_key(&files.key);
    }
    let before = files.decrypt().map_err(|e| fail(&e))?.unwrap_or_default();
    let after = match input {
        Some(text) => text,
        None => run_editor(&before)?,
    };

    Credentials::from_yaml(&after)
        .map_err(|e| CliError::usage("invalid_credentials", e.to_string()))?;
    let changed = after != before;
    if changed || !files.encrypted.exists() {
        files.write(&after).map_err(|e| fail(&e))?;
    }
    let text = match (changed, created_key) {
        (_, true) => format!(
            "wrote {} and a new key in {} (keep it out of git; set {MASTER_KEY_VAR} on the server)",
            files.encrypted.display(),
            files.key.display()
        ),
        (true, false) => format!("updated {}", files.encrypted.display()),
        (false, false) => "no changes".to_string(),
    };
    Ok(Reply {
        json: json!({
            "environment": env.to_string(),
            "file": files.encrypted.display().to_string(),
            "changed": changed,
            "key_created": created_key,
        }),
        text,
    })
}

fn read_input(path: &Path) -> Result<String, CliError> {
    use std::io::Read;
    let mut text = String::new();
    if path == Path::new("-") {
        std::io::stdin()
            .read_to_string(&mut text)
            .map_err(|e| CliError::new("io_error", e.to_string()))?;
    } else {
        text = std::fs::read_to_string(path).map_err(|e| {
            let err = CliError::new("io_error", format!("{}: {e}", path.display()));
            if e.kind() == std::io::ErrorKind::NotFound {
                err.exit(super::output::ExitCode::NotFound)
            } else {
                err
            }
        })?;
    }
    Ok(text)
}

/// A private folder that is removed when dropped, even on an error path.
struct PrivateDir(PathBuf);

impl PrivateDir {
    fn create() -> std::io::Result<Self> {
        use rand::RngCore;
        let mut bytes = [0u8; 8];
        rand::rng().fill_bytes(&mut bytes);
        let name = bytes
            .iter()
            .fold(String::from("loco-credentials-"), |mut s, b| {
                use std::fmt::Write as _;
                let _ = write!(s, "{b:02x}");
                s
            });
        let dir = std::env::temp_dir().join(name);
        #[cfg(unix)]
        let builder = {
            use std::os::unix::fs::DirBuilderExt;
            let mut builder = std::fs::DirBuilder::new();
            builder.mode(0o700);
            builder
        };
        #[cfg(not(unix))]
        let builder = std::fs::DirBuilder::new();
        builder.create(&dir)?;
        // Ctrl-C ends the process without running `Drop`: remove the
        // decrypted file first.
        if let Ok(handle) = tokio::runtime::Handle::try_current() {
            let path = dir.clone();
            handle.spawn(async move {
                if tokio::signal::ctrl_c().await.is_ok() {
                    let _ = std::fs::remove_dir_all(&path);
                    std::process::exit(130);
                }
            });
        }
        Ok(Self(dir))
    }
}

impl Drop for PrivateDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn run_editor(before: &str) -> Result<String, CliError> {
    let editor = std::env::var("VISUAL")
        .ok()
        .filter(|v| !v.trim().is_empty())
        .or_else(|| {
            std::env::var("EDITOR")
                .ok()
                .filter(|v| !v.trim().is_empty())
        })
        .ok_or_else(|| {
            CliError::usage("no_editor", "neither $VISUAL nor $EDITOR is set")
                .hint("export EDITOR=vim, or use `--from-file`")
        })?;
    let mut words = shlex::split(&editor)
        .filter(|w| !w.is_empty())
        .ok_or_else(|| CliError::usage("no_editor", format!("cannot parse $EDITOR: {editor}")))?;
    let program = words.remove(0);

    let dir = PrivateDir::create().map_err(|e| CliError::new("io_error", e.to_string()))?;
    let path = dir.0.join("credentials.yml");
    let template = if before.is_empty() {
        "# Credentials, read with credential(name=\"a.b\") in config/<env>.yaml\n\
         # smtp:\n#   password: change-me\n"
    } else {
        before
    };
    crate::credentials::write_private(&path, template, true)
        .map_err(|e| CliError::new("io_error", e.to_string()))?;

    loop {
        let status = std::process::Command::new(&program)
            .args(&words)
            .arg(&path)
            .status()
            .map_err(|e| {
                CliError::new("editor_failed", format!("could not run `{program}`: {e}"))
            })?;
        if !status.success() {
            return Err(CliError::new(
                "editor_failed",
                format!("`{program}` exited with {status}; nothing was saved"),
            ));
        }
        let text =
            std::fs::read_to_string(&path).map_err(|e| CliError::new("io_error", e.to_string()))?;
        match Credentials::from_yaml(&text) {
            Ok(_) => {
                // A comment-only file is "no credentials", not a change.
                return Ok(if text == template && before.is_empty() {
                    String::new()
                } else {
                    text
                });
            }
            Err(e) => {
                eprintln!("{e}\nPress Enter to edit again, or type q to abandon your changes.");
                let mut line = String::new();
                let read = std::io::stdin().read_line(&mut line).unwrap_or(0);
                if read == 0 || line.trim().eq_ignore_ascii_case("q") {
                    return Err(CliError::new(
                        "credentials_abandoned",
                        "the credentials were not valid YAML; nothing was saved",
                    ));
                }
            }
        }
    }
}

/// Keeps the key file out of git and out of the Docker context: adds its
/// glob to `.gitignore` and `.dockerignore` when they exist and do not
/// already name it. The rule follows the config folder, so a custom
/// `LOCO_CONFIG_FOLDER` is covered.
fn ignore_key(key: &Path) {
    let Some(dir) = key.parent() else { return };
    let rule = format!(
        "{}/*.key",
        dir.display().to_string().trim_start_matches("./")
    );
    for file in [".gitignore", ".dockerignore"] {
        let path = Path::new(file);
        let result = std::fs::read_to_string(path).and_then(|current| {
            if current.lines().any(|l| l.trim() == rule) {
                return Ok(());
            }
            let sep = if current.ends_with('\n') { "" } else { "\n" };
            std::fs::write(path, format!("{current}{sep}{rule}\n"))
        });
        match result {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                if file == ".gitignore" {
                    eprintln!("warning: no .gitignore: keep {} out of git", key.display());
                }
            }
            Err(e) => eprintln!("warning: could not update {file} to ignore {rule}: {e}"),
        }
    }
}

/// `config show`: the merged configuration, secrets masked.
pub fn config_show(config: &Config, env: &Environment) -> Result<Reply, CliError> {
    let masked = config
        .masked_json()
        .map_err(|e| CliError::new("config_error", e.to_string()))?;
    let text = serde_yaml::to_string(&masked).unwrap_or_default();
    Ok(Reply {
        json: json!({ "environment": env.to_string(), "config": masked }),
        text: text.trim_end().to_string(),
    })
}
