//! The `database` store: `loco_sessions` and `loco_remember_tokens`, created
//! idempotently on first use (the way the Postgres and `SQLite` queues create
//! theirs), on Postgres and `SQLite`.
//!
//! Every statement runs on a connection of the store's own (a fresh pooled
//! connection, or a transaction `Db::begin` opens on one), never in the app's
//! transaction block: a sign-in or sign-out is not undone when the request's
//! block rolls back. Where a second connection cannot work inside such a
//! block (a one-connection pool, or a write to `SQLite`) the call fails at
//! once; see `crate::db::own`.

use async_trait::async_trait;
use loco_orm::{raw, Connection, Db, Dialect, Executor, Primary, Transaction};

use super::{Backend, Op, Record, Remember};
use crate::db::own::{self, Access};
use crate::Result;

/// How the store names itself in errors.
const WHO: &str = "the database session store";

/// Rows deleted per purge.
const PURGE_BATCH: u32 = 500;

/// Serialises concurrent first-use DDL on Postgres (the bytes of `loco_ses`).
const DDL_LOCK: i64 = 0x6c6f_636f_5f73_6573;

#[derive(Debug)]
pub(super) struct Database {
    db: Db,
}

/// One bound value.
enum Arg {
    Text(String),
    OptText(Option<String>),
    Int(i64),
}

impl From<&str> for Arg {
    fn from(v: &str) -> Self {
        Self::Text(v.to_string())
    }
}
impl From<String> for Arg {
    fn from(v: String) -> Self {
        Self::Text(v)
    }
}
impl From<Option<String>> for Arg {
    fn from(v: Option<String>) -> Self {
        Self::OptText(v)
    }
}
impl From<i64> for Arg {
    fn from(v: i64) -> Self {
        Self::Int(v)
    }
}

/// Runs a statement written with `?` placeholders (numbered for Postgres).
async fn exec<E: Primary>(conn: &E, sql: &str, values: Vec<Arg>) -> Result<u64> {
    let stmt = values
        .into_iter()
        .fold(raw::execute(sql).portable(), |stmt, arg| match arg {
            Arg::Text(v) | Arg::OptText(Some(v)) => stmt.bind(v),
            Arg::OptText(None) => stmt.bind_null::<String>(),
            Arg::Int(v) => stmt.bind(v),
        });
    Ok(stmt.run().on(conn).await?)
}

fn json(record: &Record) -> Result<String> {
    Ok(serde_json::to_string(&record.data)?)
}

impl Database {
    pub(super) async fn init(db: Db) -> Result<Self> {
        // One transaction, and on Postgres one at a time: two processes
        // booting together would otherwise race on `CREATE TABLE IF NOT
        // EXISTS` (it is not atomic there) and one would fail.
        own::check(&db, WHO, Access::Write)?;
        let txn = db.begin().await?;
        if txn.dialect() == Dialect::Postgres {
            exec(
                &txn,
                &format!("SELECT pg_advisory_xact_lock({DDL_LOCK})"),
                vec![],
            )
            .await?;
        }
        for ddl in [
            "CREATE TABLE IF NOT EXISTS loco_sessions (id_hash VARCHAR(64) PRIMARY KEY, user_key \
             TEXT, data TEXT NOT NULL, expires_at BIGINT NOT NULL)",
            "CREATE INDEX IF NOT EXISTS loco_sessions_user_key_idx ON loco_sessions (user_key)",
            "CREATE INDEX IF NOT EXISTS loco_sessions_expires_at_idx ON loco_sessions \
             (expires_at)",
            "CREATE TABLE IF NOT EXISTS loco_remember_tokens (series VARCHAR(64) PRIMARY KEY, \
             user_key TEXT NOT NULL, generation BIGINT NOT NULL, rotated_at BIGINT NOT \
             NULL, expires_at BIGINT NOT NULL)",
            "CREATE INDEX IF NOT EXISTS loco_remember_tokens_user_key_idx ON \
             loco_remember_tokens (user_key)",
        ] {
            exec(&txn, ddl, vec![]).await?;
        }
        txn.commit().await?;
        Ok(Self { db })
    }

    /// A connection of the store's own for one call.
    async fn conn(&self, access: Access) -> Result<Connection> {
        Ok(own::connection(&self.db, WHO, access).await?)
    }

    /// A transaction on a connection of the store's own.
    async fn begin(&self) -> Result<Transaction<'_>> {
        own::check(&self.db, WHO, Access::Write)?;
        Ok(self.db.begin().await?)
    }

    async fn run<E: Primary>(&self, conn: &E, op: &Op) -> Result<()> {
        match op {
            Op::Insert { id, record } => {
                exec(
                    conn,
                    "INSERT INTO loco_sessions (id_hash, user_key, data, expires_at) VALUES (?, \
                     ?, ?, ?)",
                    vec![
                        id.as_str().into(),
                        record.user.clone().into(),
                        json(record)?.into(),
                        record.expires_at.into(),
                    ],
                )
                .await?;
            }
            Op::Update { id, record } => {
                // Only a row that is still there: a session ended while this
                // request was in flight stays ended.
                exec(
                    conn,
                    "UPDATE loco_sessions SET user_key = ?, data = ?, expires_at = ? WHERE \
                     id_hash = ?",
                    vec![
                        record.user.clone().into(),
                        json(record)?.into(),
                        record.expires_at.into(),
                        id.as_str().into(),
                    ],
                )
                .await?;
            }
            Op::Delete { id } => {
                exec(
                    conn,
                    "DELETE FROM loco_sessions WHERE id_hash = ?",
                    vec![id.as_str().into()],
                )
                .await?;
            }
            Op::RememberInsert { series, remember } => {
                exec(
                    conn,
                    "INSERT INTO loco_remember_tokens (series, user_key, generation, rotated_at, \
                     expires_at) VALUES (?, ?, ?, ?, ?)",
                    vec![
                        series.as_str().into(),
                        remember.user.clone().into(),
                        remember.generation.into(),
                        remember.rotated_at.into(),
                        remember.expires_at.into(),
                    ],
                )
                .await?;
            }
            Op::RememberDelete { series } => {
                exec(
                    conn,
                    "DELETE FROM loco_remember_tokens WHERE series = ?",
                    vec![series.as_str().into()],
                )
                .await?;
            }
        }
        Ok(())
    }
}

#[async_trait]
impl Backend for Database {
    async fn load(&self, sid: &str) -> Result<Option<Record>> {
        let row = raw::query::<(Option<String>, String, i64)>(
            "SELECT user_key, data, expires_at FROM loco_sessions WHERE id_hash = ?",
        )
        .portable()
        .bind(sid)
        .first()
        .on(&self.conn(Access::Read).await?)
        .await?;
        let Some((user, data, expires_at)) = row else {
            return Ok(None);
        };
        Ok(Some(Record {
            user,
            data: serde_json::from_str(&data)?,
            expires_at,
        }))
    }

    async fn insert(&self, sid: &str, record: &Record) -> Result<()> {
        self.run(
            &self.conn(Access::Write).await?,
            &Op::Insert {
                id: sid.to_string(),
                record: record.clone(),
            },
        )
        .await
    }

    async fn insert_restored(&self, sid: &str, record: &Record, series: &str) -> Result<bool> {
        // One statement: the row exists only if the series still did when it
        // ran, so a revoke cannot slip in between a check and the insert.
        Ok(exec(
            &self.conn(Access::Write).await?,
            "INSERT INTO loco_sessions (id_hash, user_key, data, expires_at) SELECT ?, ?, ?, ? \
             WHERE EXISTS (SELECT 1 FROM loco_remember_tokens WHERE series = ?)",
            vec![
                sid.into(),
                record.user.clone().into(),
                json(record)?.into(),
                record.expires_at.into(),
                series.into(),
            ],
        )
        .await?
            > 0)
    }

    async fn update(&self, sid: &str, record: &Record) -> Result<bool> {
        Ok(exec(
            &self.conn(Access::Write).await?,
            "UPDATE loco_sessions SET user_key = ?, data = ?, expires_at = ? WHERE id_hash = ?",
            vec![
                record.user.clone().into(),
                json(record)?.into(),
                record.expires_at.into(),
                sid.into(),
            ],
        )
        .await?
            > 0)
    }

    async fn delete(&self, sid: &str) -> Result<()> {
        self.run(
            &self.conn(Access::Write).await?,
            &Op::Delete {
                id: sid.to_string(),
            },
        )
        .await
    }

    async fn revoke_user(&self, user: &str) -> Result<u64> {
        let txn = self.begin().await?;
        let sessions = exec(
            &txn,
            "DELETE FROM loco_sessions WHERE user_key = ?",
            vec![user.into()],
        )
        .await?;
        let remember = exec(
            &txn,
            "DELETE FROM loco_remember_tokens WHERE user_key = ?",
            vec![user.into()],
        )
        .await?;
        txn.commit().await?;
        Ok(sessions + remember)
    }

    async fn remember_get(&self, series: &str) -> Result<Option<Remember>> {
        let row = raw::query::<(String, i64, i64, i64)>(
            "SELECT user_key, generation, rotated_at, expires_at FROM loco_remember_tokens \
             WHERE series = ?",
        )
        .portable()
        .bind(series)
        .first()
        .on(&self.conn(Access::Read).await?)
        .await?;
        let Some((user, generation, rotated_at, expires_at)) = row else {
            return Ok(None);
        };
        Ok(Some(Remember {
            user,
            generation,
            rotated_at,
            expires_at,
        }))
    }

    async fn remember_insert(&self, series: &str, remember: &Remember) -> Result<()> {
        self.run(
            &self.conn(Access::Write).await?,
            &Op::RememberInsert {
                series: series.to_string(),
                remember: remember.clone(),
            },
        )
        .await
    }

    async fn remember_cas(
        &self,
        series: &str,
        expected_generation: i64,
        r: &Remember,
    ) -> Result<bool> {
        Ok(exec(
            &self.conn(Access::Write).await?,
            "UPDATE loco_remember_tokens SET generation = ?, rotated_at = ?, expires_at = ? \
             WHERE series = ? AND generation = ?",
            vec![
                r.generation.into(),
                r.rotated_at.into(),
                r.expires_at.into(),
                series.into(),
                expected_generation.into(),
            ],
        )
        .await?
            > 0)
    }

    async fn remember_delete(&self, series: &str) -> Result<()> {
        self.run(
            &self.conn(Access::Write).await?,
            &Op::RememberDelete {
                series: series.to_string(),
            },
        )
        .await
    }

    async fn purge_expired(&self, now: i64) -> Result<u64> {
        let conn = self.conn(Access::Write).await?;
        let mut deleted = 0;
        for (table, key) in [
            ("loco_sessions", "id_hash"),
            ("loco_remember_tokens", "series"),
        ] {
            deleted += exec(
                &conn,
                &format!(
                    "DELETE FROM {table} WHERE {key} IN (SELECT {key} FROM {table} WHERE \
                     expires_at < ? LIMIT {PURGE_BATCH})"
                ),
                vec![now.into()],
            )
            .await?;
        }
        Ok(deleted)
    }

    /// All or nothing: a sign-out never leaves the remember series alive
    /// while the session is gone, or the other way round.
    async fn apply(&self, ops: &[Op]) -> Result<()> {
        let txn = self.begin().await?;
        for op in ops {
            self.run(&txn, op).await?;
        }
        txn.commit().await?;
        Ok(())
    }
}
