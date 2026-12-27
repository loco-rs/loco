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

/// The decrypted YAML of a file that must be there.
fn decrypted(env: &Environment) -> Result<String, CliError> {
    remove_leftovers(None);
    let files = files_for(env);
    files.decrypt().map_err(|e| fail(&e))?.ok_or_else(|| {
        CliError::not_found(
            "credentials_not_found",
            format!("{} does not exist", files.encrypted.display()),
        )
        .hint(format!(
            "run `cargo loco credentials edit --environment {env}`"
        ))
    })
}

/// `credentials show`: the decrypted YAML.
pub fn show(env: &Environment) -> Result<Reply, CliError> {
    let yaml = decrypted(env)?;
    let tree: serde_yaml::Value = serde_yaml::from_str(&yaml).unwrap_or(serde_yaml::Value::Null);
    Ok(Reply {
        json: json!({ "environment": env.to_string(), "credentials": tree }),
        text: yaml.trim_end().to_string(),
    })
}

/// `credentials fetch`: one credential, for a script. A value that is no
/// scalar prints as YAML.
pub fn fetch(env: &Environment, name: &str) -> Result<Reply, CliError> {
    let credentials = Credentials::from_yaml(&decrypted(env)?).map_err(|e| fail(&e))?;
    let value = credentials
        .node(name)
        .filter(|value| !value.is_null())
        .ok_or_else(|| {
            CliError::not_found(
                "credential_not_found",
                format!("the {env} credentials have no `{name}`"),
            )
            .hint(format!(
                "`cargo loco credentials show --environment {env}` prints them all"
            ))
        })?;
    let text = match credentials.get(name) {
        Some(text) => text,
        None => serde_yaml::to_string(value)
            .map_err(|e| CliError::new("credentials_error", e.to_string()))?
            .trim_end()
            .to_string(),
    };
    Ok(Reply {
        json: json!({ "environment": env.to_string(), "name": name, "value": value }),
        text,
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
    // With an editor, `PrivateDir::create` does it.
    if from_file.is_some() {
        remove_leftovers(None);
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

/// The start of the temporary folder's name; 16 hex digits follow.
const TEMP_PREFIX: &str = "loco-credentials-";
/// The decrypted file inside it.
const TEMP_FILE: &str = "credentials.yml";

/// A private folder that is removed when dropped, even on an error path, and
/// when a signal ends the process.
struct PrivateDir {
    path: PathBuf,
    /// Held locked while the folder is in use. A killed process loses the
    /// lock, which is how the next run knows its folder is a leftover.
    #[cfg(unix)]
    _lock: std::fs::File,
}

impl PrivateDir {
    fn create() -> std::io::Result<Self> {
        use rand::RngCore;
        let mut bytes = [0u8; 8];
        rand::rng().fill_bytes(&mut bytes);
        let name = bytes.iter().fold(String::from(TEMP_PREFIX), |mut s, b| {
            use std::fmt::Write as _;
            let _ = write!(s, "{b:02x}");
            s
        });
        let path = std::env::temp_dir().join(name);
        // Before anything is written, so no signal finds it unprotected.
        remove_on_signal(path.clone())?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            std::fs::DirBuilder::new().mode(0o700).create(&path)?;
            // Dropped on an error, so the folder does not stay.
            let lock = std::fs::File::open(&path)
                .and_then(|lock| lock.try_lock().map(|()| lock).map_err(Into::into))
                .inspect_err(|_| drop(std::fs::remove_dir(&path)))?;
            remove_leftovers(Some(&path));
            Ok(Self { path, _lock: lock })
        }
        #[cfg(not(unix))]
        {
            std::fs::create_dir(&path)?;
            Ok(Self { path })
        }
    }
}

impl Drop for PrivateDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

/// Removes the folders that killed runs left behind, except `own`. A folder
/// goes only when it is certainly one of them: the exact name, a real folder of
/// this user with the mode it was made with, no run holding its lock, and in it
/// only the credentials file and what editors put beside it.
#[cfg(unix)]
fn remove_leftovers(own: Option<&Path>) {
    use std::os::unix::fs::MetadataExt;
    let Ok(entries) = std::fs::read_dir(std::env::temp_dir()) else {
        return;
    };
    let user = rustix::process::geteuid().as_raw();
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(found) = std::fs::symlink_metadata(&path) else {
            continue;
        };
        if own == Some(path.as_path())
            || !is_temp_name(&entry.file_name())
            || !found.is_dir()
            || found.uid() != user
            || found.mode() & 0o777 != 0o700
        {
            continue;
        }
        let Ok(lock) = std::fs::File::open(&path) else {
            continue;
        };
        if lock.try_lock().is_err() || !holds_only_credentials(&path) {
            continue;
        }
        match std::fs::remove_dir_all(&path) {
            Ok(()) => crate::say::say_err!(
                "removed {}, left by an earlier `credentials edit` that was killed",
                path.display()
            ),
            Err(e) => crate::say::say_err!(
                "warning: could not remove {}, which holds decrypted credentials: {e}",
                path.display()
            ),
        }
    }
}

/// Nothing tells a killed run's folder from a live one's here.
#[cfg(not(unix))]
const fn remove_leftovers(_own: Option<&Path>) {}

#[cfg(unix)]
fn is_temp_name(name: &std::ffi::OsStr) -> bool {
    name.to_str()
        .and_then(|name| name.strip_prefix(TEMP_PREFIX))
        .is_some_and(|id| {
            id.len() == 16 && id.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
        })
}

/// Whether `dir` has the credentials file, or an editor's copy of it (vim's
/// `.credentials.yml.swp`, `credentials.yml~`), and nothing else. An empty
/// folder may be a run that has just started, and holds no secret.
#[cfg(unix)]
fn holds_only_credentials(dir: &Path) -> bool {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return false;
    };
    let mut any = false;
    for entry in entries {
        let Ok(entry) = entry else { return false };
        let ours = entry.file_name().to_string_lossy().contains(TEMP_FILE)
            && entry.file_type().is_ok_and(|kind| !kind.is_dir());
        if !ours {
            return false;
        }
        any = true;
    }
    any
}

/// Removes `dir` when a signal is about to end the process, which would not
/// run `Drop`. SIGKILL cannot be caught: [`remove_leftovers`].
///
/// It has a thread of its own, since the command blocks on the editor.
#[cfg(unix)]
fn remove_on_signal(dir: PathBuf) -> std::io::Result<()> {
    use tokio::signal::unix::{signal, SignalKind};
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let kinds = [
        SignalKind::hangup(),
        SignalKind::interrupt(),
        SignalKind::quit(),
        SignalKind::terminate(),
        SignalKind::alarm(),
        SignalKind::user_defined1(),
        SignalKind::user_defined2(),
    ];
    let mut signals = {
        let _entered = runtime.enter();
        kinds
            .into_iter()
            .map(|kind| Ok((kind.as_raw_value(), signal(kind)?)))
            .collect::<std::io::Result<Vec<_>>>()?
    };
    std::thread::Builder::new()
        .name("credentials-signals".to_string())
        .spawn(move || {
            let number = runtime.block_on(std::future::poll_fn(|cx| {
                for (number, signal) in &mut signals {
                    if signal.poll_recv(cx).is_ready() {
                        return std::task::Poll::Ready(*number);
                    }
                }
                std::task::Poll::Pending
            }));
            let _ = std::fs::remove_dir_all(&dir);
            // What a shell reports for a process the signal ended.
            std::process::exit(128 + number);
        })?;
    Ok(())
}

#[cfg(not(unix))]
fn remove_on_signal(dir: PathBuf) -> std::io::Result<()> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    std::thread::Builder::new()
        .name("credentials-signals".to_string())
        .spawn(move || {
            if runtime.block_on(tokio::signal::ctrl_c()).is_ok() {
                let _ = std::fs::remove_dir_all(&dir);
                std::process::exit(130);
            }
        })?;
    Ok(())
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
    let path = dir.path.join(TEMP_FILE);
    let template = if before.is_empty() {
        "# Credentials, read with credential(name=\"a.b\") in config/<env>.yaml\n\
         # smtp:\n#   password: change-me\n"
    } else {
        before
    };
    crate::credentials::write_private(&path, template)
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
                crate::say::say_err!(
                    "{e}\nPress Enter to edit again, or type q to abandon your changes."
                );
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
                    crate::say::say_err!(
                        "warning: no .gitignore: keep {} out of git",
                        key.display()
                    );
                }
            }
            Err(e) => {
                crate::say::say_err!("warning: could not update {file} to ignore {rule}: {e}");
            }
        }
    }
}

/// `config show`: the merged configuration, secrets masked.
pub fn config_show(config: &Config, env: &Environment) -> Result<Reply, CliError> {
    let masked = config
        .masked_in_force(env)
        .map_err(|e| CliError::new("config_error", e.to_string()))?;
    let text = serde_yaml::to_string(&masked).unwrap_or_default();
    Ok(Reply {
        json: json!({ "environment": env.to_string(), "config": masked }),
        text: text.trim_end().to_string(),
    })
}
