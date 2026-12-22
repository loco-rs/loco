//! In production a command that writes needs `--write`, and leaves an audit
//! line naming who ran it (`LOCO_ACTOR`).

use super::output::{CliError, ExitCode};
use crate::{env_vars, environment::Environment};

/// A production write that was allowed; [`Audit::record`] writes its line to
/// the log once there is one.
#[derive(Debug)]
pub struct Audit {
    actor: String,
    command: String,
}

impl Audit {
    /// Write the audit line through the logger.
    pub fn record(&self) {
        tracing::info!(
            target: "loco_rs::audit",
            actor = %self.actor,
            command = %self.command,
            "production write"
        );
    }
}

/// Allow `command`, which writes: outside production always, in production only
/// with `--write`. The audit line also goes to stderr, so no log setting can
/// drop it.
///
/// # Errors
/// `write_required`, exit status 3, in production without `--write`.
pub fn require_write(
    command: &str,
    write: bool,
    environment: &Environment,
) -> Result<Option<Audit>, CliError> {
    if *environment != Environment::Production {
        return Ok(None);
    }
    if !write {
        return Err(CliError::new(
            "write_required",
            format!("`{command}` writes to production"),
        )
        .exit(ExitCode::NeedsConfirmation)
        .hint("rerun with --write"));
    }
    let actor = env_vars::var(env_vars::ACTOR)
        .filter(|actor| !actor.is_empty())
        .unwrap_or_else(|| "unknown".to_string());
    eprintln!("audit: actor={actor} command=\"{command}\" environment=production");
    Ok(Some(Audit {
        actor,
        command: command.to_string(),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_production_asks_for_write() {
        assert!(
            require_write("db migrate", false, &Environment::Development)
                .unwrap()
                .is_none()
        );
        let err = require_write("db migrate", false, &Environment::Production).unwrap_err();
        assert_eq!(err.code, "write_required");
        assert_eq!(err.exit, ExitCode::NeedsConfirmation);
        let audit = require_write("db migrate", true, &Environment::Production).unwrap();
        assert!(audit.is_some());
    }
}
