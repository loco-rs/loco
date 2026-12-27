//! What a command that may not write does to the connections Loco opens outside its session: in
//! `Hooks::after_context`, an initializer, a task the app spawned.
//!
//! The process is held as a whole. It runs one command and ends, and a process that runs any
//! other command never sets this.

use std::sync::{Arc, OnceLock};

use loco_orm::{Db, Protection};

use super::{contain, session::Mode};
#[cfg(any(feature = "redis", test))]
use crate::cache::Cache;
use crate::{bgworker::Queue, storage::Storage, Result};

static HELD: OnceLock<Held> = OnceLock::new();

pub struct Held {
    protection: Protection,
    /// `None` in a sandbox outside production, which undoes only the database.
    refusals: Option<contain::Refusals>,
}

/// Holds the process for a command that runs in `mode`. Call it before the app starts.
pub fn hold(mode: Mode, production: bool) {
    if let Some(protection) = mode.protection() {
        let refusals = mode.contained(production).map(contain::Refusals::new);
        let _ = HELD.set(Held {
            protection,
            refusals,
        });
    }
}

/// How this process is held; `None` when it may write.
pub fn held() -> Option<&'static Held> {
    HELD.get()
}

impl Held {
    pub(super) const fn refusals(&self) -> Option<&contain::Refusals> {
        self.refusals.as_ref()
    }

    /// `db`, held as the app's own database is.
    pub async fn database(&self, db: Db) -> Result<Db> {
        let db = db.pinned_protected(self.protection).await?;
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
