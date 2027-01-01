//! What a command that may not write does to the connections Loco opens: the app's own, and those
//! of `Hooks::after_context`, an initializer, a task the app spawned.
//!
//! The process is held as a whole. It runs one command and ends, and a process that runs any
//! other command never sets this.

mod contain;

use std::sync::{Arc, OnceLock};

#[cfg(loco_db)]
use loco_orm::{Db, Protection};

#[cfg(any(feature = "redis", test))]
use crate::cache::Cache;
use crate::{
    bgworker::Queue,
    cli::output::{CliError, ExitCode},
    storage::Storage,
};
pub use contain::Refusals;
#[cfg(all(feature = "console", loco_db))]
pub use contain::{contain, sandbox_jobs, HeldMail};

static HELD: OnceLock<Held> = OnceLock::new();

/// What a session may do to the database.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(not(all(feature = "console", loco_db)), allow(dead_code))]
pub enum Mode {
    /// Every statement commits on its own.
    ReadWrite,
    /// One transaction, rolled back on exit.
    Sandbox,
    /// One read-only transaction: the database refuses writes.
    ReadOnly,
}

impl Mode {
    /// The mode of a command without a flag: read-only on production.
    #[cfg(all(feature = "console", loco_db))]
    pub const fn by_default(production: bool) -> Self {
        if production {
            Self::ReadOnly
        } else {
            Self::ReadWrite
        }
    }

    /// How the database is protected; `None` when it is not.
    #[cfg(loco_db)]
    pub const fn protection(self) -> Option<Protection> {
        match self {
            Self::ReadWrite => None,
            Self::Sandbox => Some(Protection::Sandbox),
            Self::ReadOnly => Some(Protection::ReadOnly),
        }
    }

    /// Why this mode keeps the app's code from everything but reads. A sandbox
    /// outside production undoes only the database, as it always did.
    pub(crate) fn contained(self, production: bool) -> Option<&'static str> {
        match self {
            Self::ReadOnly => Some("the session is read-only"),
            Self::Sandbox if production => {
                Some("a production sandbox is read-only outside the database")
            }
            _ => None,
        }
    }
}

pub struct Held {
    mode: Mode,
    /// `None` in a sandbox outside production, which undoes only the database.
    refusals: Option<Refusals>,
}

/// Holds the process for a command that runs in `mode`. Call it before the app starts.
pub fn hold(mode: Mode, production: bool) {
    if mode != Mode::ReadWrite {
        let _ = HELD.set(Held {
            mode,
            refusals: mode.contained(production).map(Refusals::new),
        });
    }
}

/// How this process is held; `None` when it may write.
pub fn held() -> Option<&'static Held> {
    HELD.get()
}

/// What this process refused since it was last asked, also when the app went on after it. Waits
/// for the jobs that run in the process, which may still try something.
pub async fn take_refusals() -> Vec<String> {
    let Some(refusals) = held().and_then(Held::refusals) else {
        return Vec::new();
    };
    crate::bgworker::in_process::finish().await;
    refusals.take()
}

/// A command refused something: exit status 3, as every refusal.
pub fn refused(message: String, mode: Mode) -> CliError {
    CliError::new("read_only", message)
        .exit(ExitCode::NeedsConfirmation)
        .hint(if mode == Mode::Sandbox {
            "rerun without --sandbox; in production also with --write"
        } else {
            "rerun with --write to allow writes"
        })
}

/// The error of a command whose app was refused something while it started, or `None`.
pub async fn refused_at_start() -> Option<CliError> {
    let refusals = take_refusals().await;
    let held = held().filter(|_| !refusals.is_empty())?;
    let message = format!("while the app started, {}", refusals.join("; "));
    Some(refused(message, held.mode))
}

/// The error of a command that was refused something and did not say so, or `None`.
pub async fn refused_unsaid() -> Option<CliError> {
    let refusals = take_refusals().await;
    let held = held().filter(|_| !refusals.is_empty())?;
    Some(refused(refusals.join("; "), held.mode))
}

impl Held {
    pub const fn refusals(&self) -> Option<&Refusals> {
        self.refusals.as_ref()
    }

    /// `db`, held as the app's own database is.
    #[cfg(loco_db)]
    pub async fn database(&self, db: Db) -> crate::Result<Db> {
        let Some(protection) = self.mode.protection() else {
            return Ok(db);
        };
        let db = db.pinned_protected(protection).await?;
        if let Some(refusals) = &self.refusals {
            refusals.watch(db.clone());
        }
        Ok(db)
    }

    /// `queue`, which takes no job and changes none.
    pub fn queue(&self, queue: Arc<Queue>) -> Arc<Queue> {
        match &self.refusals {
            Some(refusals) => Arc::new(contain::read_only_queue(Some(queue), refusals)),
            None => queue,
        }
    }

    /// `cache`, for reads.
    #[cfg(any(feature = "redis", test))]
    pub fn cache(&self, cache: Arc<Cache>) -> Arc<Cache> {
        match &self.refusals {
            Some(refusals) => Arc::new(contain::read_only_cache(cache, refusals)),
            None => cache,
        }
    }

    /// `storage`, for reads.
    pub fn storage(&self, storage: Storage) -> Storage {
        match &self.refusals {
            Some(refusals) => contain::read_only_storage(&Arc::new(storage), refusals),
            None => storage,
        }
    }

    /// The error of a mail that would go to a mail server; `None` when it may.
    #[cfg(feature = "mailer")]
    pub fn mail(&self) -> Option<crate::Error> {
        self.refusals
            .as_ref()
            .map(|refusals| crate::Error::Message(refusals.refuse("sending mail")))
    }
}
