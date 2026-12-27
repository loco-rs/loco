//! Tells the worker processes of a Postgres queue about new jobs with `NOTIFY`, so that they need not
//! wait for their next look at the queue.
//!
//! A notice is only a hint. Workers look at the queue every `poll_interval_sec` as well, so a lost
//! notice costs that long and never a job.
//!
//! `NOTIFY` takes a lock on the whole database while its transaction commits. So a notice is never
//! part of the transaction that queues a job, the app's or our own: it is a statement of its own, sent
//! after the commit, and at most one every [`PAUSE`] for each process.
use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex, PoisonError},
    time::Duration,
};

use serde::{Deserialize, Serialize};
use sqlx::{
    postgres::{PgListener, PgPoolOptions},
    Connection, PgPool,
};
use tokio::time::{sleep, timeout};
use tokio_util::sync::CancellationToken;

use super::{checkout, logins, process::Wake};

/// The pause after a notice. Jobs queued meanwhile are in the next one.
const PAUSE: Duration = Duration::from_millis(10);

/// How long a notice waits for an idle connection. It takes none that a job or a request waits for.
const IDLE_CONNECTION: Duration = Duration::from_secs(1);

/// How long a statement, a login or our own notice may take.
const ANSWER: Duration = Duration::from_secs(5);

/// After this long without a notice, the process sends itself one: a dead connection stays silent.
const SILENCE: Duration = Duration::from_secs(60);

/// The first and the longest pause before listening again.
const RETRY: (Duration, Duration) = (Duration::from_secs(1), Duration::from_secs(300));

/// Postgres refuses a payload of 8000 bytes.
const LONGEST: usize = 7999;

/// The channel has the id of the table in its name: apps may share a database. A notice may be lost,
/// so the server need not wait for its disk to commit one.
const NOTIFY: &str = "SELECT set_config('synchronous_commit', 'off', true), \
                      pg_notify('loco_queue_' || 'pg_loco_queue'::regclass::oid, $1)";
const CHANNEL: &str = "SELECT 'loco_queue_' || 'pg_loco_queue'::regclass::oid";

/// Jobs that were queued, by who may take them.
#[derive(Debug, Default, Serialize, Deserialize)]
struct Notice {
    /// The queue handle that sent it.
    from: String,
    /// How many jobs have no tags.
    untagged: usize,
    /// How many jobs have this tag.
    tagged: BTreeMap<String, usize>,
    /// There were too many tags to name.
    any: bool,
}

impl Notice {
    fn add(&mut self, jobs: usize, tags: Option<&[String]>) {
        let Some(tags) = tags else {
            self.untagged += jobs;
            return;
        };
        for tag in tags {
            if let Some(count) = self.tagged.get_mut(tag) {
                *count += jobs;
            } else {
                self.tagged.insert(tag.clone(), jobs);
            }
        }
    }

    /// How many of the jobs a worker with `tags` may take, at most.
    fn jobs_for(&self, tags: &[String]) -> usize {
        if self.any {
            usize::MAX
        } else if tags.is_empty() {
            self.untagged
        } else {
            tags.iter().filter_map(|tag| self.tagged.get(tag)).sum()
        }
    }

    fn payload(&self) -> Option<String> {
        let text = serde_json::to_string(self).ok()?;
        if text.len() <= LONGEST {
            return Some(text);
        }
        serde_json::to_string(&Self {
            from: self.from.clone(),
            any: true,
            ..Self::default()
        })
        .ok()
    }
}

#[derive(Default)]
struct Unsent {
    notice: Notice,
    /// Whether a task is sending. It ends when nothing is left.
    sending: bool,
}

/// Sends and hears the notices of one queue handle.
#[derive(Clone)]
pub(super) struct Notices(Arc<Inner>);

struct Inner {
    id: String,
    pool: PgPool,
    unsent: Mutex<Unsent>,
}

impl Notices {
    pub(super) fn new(pool: PgPool) -> Self {
        Self(Arc::new(Inner {
            id: ulid::Ulid::new().to_string(),
            pool,
            unsent: Mutex::default(),
        }))
    }

    /// `jobs` with these tags have been queued. Returns at once; the notice is sent in the background.
    pub(super) fn added(&self, jobs: usize, tags: Option<&[String]>) {
        if jobs == 0 {
            return;
        }
        let mut unsent = self.0.unsent.lock().unwrap_or_else(PoisonError::into_inner);
        unsent.notice.add(jobs, tags);
        if !std::mem::replace(&mut unsent.sending, true) {
            logins().spawn(self.clone().send_unsent());
        }
    }

    async fn send_unsent(self) {
        loop {
            let mut notice = {
                let mut unsent = self.0.unsent.lock().unwrap_or_else(PoisonError::into_inner);
                if unsent.notice.untagged == 0 && unsent.notice.tagged.is_empty() {
                    unsent.sending = false;
                    return;
                }
                std::mem::take(&mut unsent.notice)
            };
            notice.from.clone_from(&self.0.id);
            if let Some(payload) = notice.payload()
                && timeout(IDLE_CONNECTION, self.send(&payload)).await.is_err()
            {
                tracing::debug!("no notice of new jobs: the queue's connections are busy");
            }
            sleep(PAUSE).await;
        }
    }

    /// Sends a notice on a connection nobody else wants right now.
    async fn send(&self, payload: &str) {
        while !self.0.pool.is_closed() {
            let mut conn = match self.0.pool.try_acquire() {
                Some(conn) => conn,
                // `min_connections: 0`, and only the app's own transactions queue jobs.
                None if self.0.pool.size() == 0 => match checkout(&self.0.pool).await {
                    Ok(conn) => conn,
                    Err(err) => return tracing::debug!(error = %err, "no notice of new jobs"),
                },
                None => {
                    sleep(PAUSE).await;
                    continue;
                }
            };
            match sqlx::query(NOTIFY).bind(payload).execute(&mut *conn).await {
                Err(err) if super::is_lost(&err) => {
                    let _ = conn.detach().close_hard().await;
                }
                Err(err) => return tracing::debug!(error = %err, "no notice of new jobs"),
                Ok(_) => return,
            }
        }
    }

    /// Rouses workers with `tags` when another process queued jobs for them, until `token` is
    /// cancelled. Uses one connection, which is not of the pool.
    pub(super) async fn listen(
        self,
        tags: Vec<String>,
        workers: usize,
        wake: Wake,
        token: CancellationToken,
    ) {
        let mut pause = RETRY.0;
        let mut told = false;
        while !token.is_cancelled() {
            let pool = PgPoolOptions::new()
                .max_connections(1)
                .acquire_timeout(ANSWER)
                .connect_lazy_with((*self.0.pool.connect_options()).clone());
            let works = || {
                if told {
                    tracing::info!("notices of new jobs arrive again");
                }
                told = false;
                pause = RETRY.0;
                // Some may have been missed.
                wake.jobs(workers);
            };
            let lost = token
                .run_until_cancelled(self.hear(&pool, &tags, &wake, works))
                .await;
            let _ = timeout(ANSWER, pool.close()).await;
            let Some(reason) = lost else { return };
            if !told {
                tracing::warn!(
                    reason,
                    "PostgreSQL's notices of new jobs do not arrive, so jobs queued by other \
                     processes start at the next look at the queue (queue.poll_interval_sec). \
                     Behind a pooler in transaction mode they never arrive: set \
                     queue.enable_listen_notify to false"
                );
                told = true;
            }
            token.run_until_cancelled(sleep(pause)).await;
            pause = (pause * 2).min(RETRY.1);
        }
    }

    /// Hears notices until none arrive any more, and says why. Calls `works` once one did.
    async fn hear(
        &self,
        pool: &PgPool,
        tags: &[String],
        wake: &Wake,
        works: impl FnOnce(),
    ) -> String {
        let mut works = Some(works);
        let start = async {
            let mut listener = PgListener::connect_with(pool).await?;
            // A new connection has missed notices, which is for `listen` to know.
            listener.eager_reconnect(false);
            let channel: String = sqlx::query_scalar(CHANNEL).fetch_one(&mut listener).await?;
            listener.listen(&channel).await?;
            Ok::<_, sqlx::Error>(listener)
        };
        let mut listener = match timeout(ANSWER, start).await {
            Ok(Ok(listener)) => listener,
            Ok(Err(err)) => return err.to_string(),
            Err(_) => return "the server does not answer".to_string(),
        };
        let mut asked = false;
        loop {
            // A pooler may accept `LISTEN` and pass on nothing, so only a notice proves that they
            // arrive.
            if works.is_some() && !asked {
                asked = true;
                if let Err(err) = self.ask().await {
                    return err.to_string();
                }
            }
            let limit = if asked { ANSWER } else { SILENCE };
            let heard = match timeout(limit, listener.try_recv()).await {
                Ok(Ok(Some(heard))) => heard,
                Ok(Ok(None)) => return "the connection was closed".to_string(),
                Ok(Err(err)) => return err.to_string(),
                Err(_) if asked => return "our own notice did not arrive".to_string(),
                Err(_) => {
                    asked = true;
                    if let Err(err) = self.ask().await {
                        return err.to_string();
                    }
                    continue;
                }
            };
            asked = false;
            if let Some(works) = works.take() {
                works();
            }
            // The jobs of this process have roused its workers already.
            if let Ok(notice) = serde_json::from_str::<Notice>(heard.payload())
                && notice.from != self.0.id
            {
                wake.jobs(notice.jobs_for(tags));
            }
        }
    }

    /// Sends this process a notice, on a connection of the pool: a pooler that loses notices may pass
    /// on those of the listening connection itself.
    async fn ask(&self) -> sqlx::Result<()> {
        let notice = Notice {
            from: self.0.id.clone(),
            ..Notice::default()
        };
        let mut conn = checkout(&self.0.pool).await?;
        sqlx::query(NOTIFY)
            .bind(notice.payload())
            .execute(&mut *conn)
            .await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests;
