//! The `database` store: `loco_sessions` and `loco_remember_tokens`, created
//! idempotently on first use (the way the Postgres and `SQLite` queues create
//! theirs), on Postgres and `SQLite`.
//!
//! Its statements run on the app's database like a model's, as Rails' session
//! store does: inside a transaction block open on the same database they join
//! it, and commit or roll back with it (see `crate::db::own`).

use futures_util::future::BoxFuture;
use loco_orm::{raw, Db, Dialect, Primary};

use super::{Backend, Op, Record, Remember};
use crate::db::own;
use crate::Result;

/// Rows deleted per purge.
const PURGE_BATCH: u32 = 500;

/// Serialises concurrent first-use DDL on Postgres (the bytes of `loco_ses`).
const DDL_LOCK: i64 = 0x6c6f_636f_5f73_6573;

#[derive(Debug)]
pub(super) struct Database {
    db: Db,
}

/// One bound value.
enum Arg<'a> {
    Text(&'a str),
    OptText(Option<&'a str>),
    Json(String),
    Int(i64),
}

impl<'a> From<&'a str> for Arg<'a> {
    fn from(v: &'a str) -> Self {
        Self::Text(v)
    }
}
impl<'a> From<Option<&'a str>> for Arg<'a> {
    fn from(v: Option<&'a str>) -> Self {
        Self::OptText(v)
    }
}
impl From<i64> for Arg<'_> {
    fn from(v: i64) -> Self {
        Self::Int(v)
    }
}

/// Runs a statement written with `?` placeholders (numbered for Postgres).
async fn exec<E: Primary, const N: usize>(
    conn: &E,
    sql: &str,
    values: [Arg<'_>; N],
) -> Result<u64> {
    let stmt = values
        .into_iter()
        .fold(raw::execute(sql).portable(), |stmt, arg| match arg {
            Arg::Text(v) | Arg::OptText(Some(v)) => stmt.bind(v),
            Arg::OptText(None) => stmt.bind_null::<String>(),
            Arg::Json(v) => stmt.bind(v),
            Arg::Int(v) => stmt.bind(v),
        });
    Ok(stmt.run().on(conn).await?)
}

fn json(record: &Record) -> Result<Arg<'static>> {
    Ok(Arg::Json(serde_json::to_string(&record.data)?))
}

/// The store's tables and indexes, idempotently.
async fn create_tables<E: Primary>(conn: &E) -> Result<()> {
    if conn.dialect() == Dialect::Postgres {
        exec(
            conn,
            &format!("SELECT pg_advisory_xact_lock({DDL_LOCK})"),
            [],
        )
        .await?;
        // A role that cannot create tables is refused `IF NOT EXISTS` too. All of them are made in
        // one transaction, so the last one stands for the rest.
        if own::pg_relation_exists(conn, "loco_remember_tokens_user_key_idx").await? {
            return Ok(());
        }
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
        exec(conn, ddl, []).await?;
    }
    Ok(())
}

/// Every session and remember token of `user`; how many rows went.
async fn revoke<E: Primary>(conn: &E, user: &str) -> Result<u64> {
    let sessions = exec(
        conn,
        "DELETE FROM loco_sessions WHERE user_key = ?",
        [user.into()],
    )
    .await?;
    let remember = exec(
        conn,
        "DELETE FROM loco_remember_tokens WHERE user_key = ?",
        [user.into()],
    )
    .await?;
    Ok(sessions + remember)
}

impl Database {
    pub(super) async fn init(db: Db) -> Result<Self> {
        // One transaction, and on Postgres one at a time: two processes
        // booting together would otherwise race on `CREATE TABLE IF NOT
        // EXISTS` (it is not atomic there) and one would fail. Inside an
        // app's block, that block is the transaction.
        if own::in_block_on(&db) {
            create_tables(&db).await?;
        } else {
            let txn = db.begin().await?;
            create_tables(&txn).await?;
            txn.commit().await?;
        }
        Ok(Self { db })
    }
}

async fn insert<E: Primary>(conn: &E, sid: &str, record: &Record) -> Result<()> {
    exec(
        conn,
        "INSERT INTO loco_sessions (id_hash, user_key, data, expires_at) VALUES (?, ?, ?, ?)",
        [
            sid.into(),
            record.user.as_deref().into(),
            json(record)?,
            record.expires_at.into(),
        ],
    )
    .await?;
    Ok(())
}

/// Rewrites only a row that is still there: a session ended while this request
/// was in flight stays ended.
async fn update<E: Primary>(conn: &E, sid: &str, record: &Record) -> Result<bool> {
    let updated = exec(
        conn,
        "UPDATE loco_sessions SET user_key = ?, data = ?, expires_at = ? WHERE id_hash = ?",
        [
            record.user.as_deref().into(),
            json(record)?,
            record.expires_at.into(),
            sid.into(),
        ],
    )
    .await?;
    Ok(updated > 0)
}

async fn delete<E: Primary>(conn: &E, sid: &str) -> Result<()> {
    let sql = "DELETE FROM loco_sessions WHERE id_hash = ?";
    exec(conn, sql, [sid.into()]).await?;
    Ok(())
}

async fn remember_insert<E: Primary>(conn: &E, series: &str, r: &Remember) -> Result<()> {
    exec(
        conn,
        "INSERT INTO loco_remember_tokens (series, user_key, generation, rotated_at, expires_at) \
         VALUES (?, ?, ?, ?, ?)",
        [
            series.into(),
            r.user.as_str().into(),
            r.generation.into(),
            r.rotated_at.into(),
            r.expires_at.into(),
        ],
    )
    .await?;
    Ok(())
}

async fn remember_delete<E: Primary>(conn: &E, series: &str) -> Result<()> {
    let sql = "DELETE FROM loco_remember_tokens WHERE series = ?";
    exec(conn, sql, [series.into()]).await?;
    Ok(())
}

async fn run<E: Primary>(conn: &E, op: &Op) -> Result<()> {
    match op {
        Op::Insert { id, record } => insert(conn, id, record).await,
        Op::Update { id, record } => update(conn, id, record).await.map(|_| ()),
        Op::Delete { id } => delete(conn, id).await,
        Op::RememberInsert { series, remember } => remember_insert(conn, series, remember).await,
        Op::RememberDelete { series } => remember_delete(conn, series).await,
    }
}

impl Backend for Database {
    own::boxed_methods! {
        fn load['a](sid: &'a str) -> Result<Option<Record>> = load_boxed;
        fn insert['a, 'b](sid: &'a str, record: &'b Record) -> Result<()> = insert_boxed;
        fn insert_restored['a, 'b, 'c](
            sid: &'a str, record: &'b Record, series: &'c str
        ) -> Result<bool> = insert_restored_boxed;
        fn update['a, 'b](sid: &'a str, record: &'b Record) -> Result<bool> = update_boxed;
        fn delete['a](sid: &'a str) -> Result<()> = delete_boxed;
        fn revoke_user['a](user: &'a str) -> Result<u64> = revoke_user_boxed;
        fn remember_get['a](series: &'a str) -> Result<Option<Remember>> = remember_get_boxed;
        fn remember_insert['a, 'b](series: &'a str, remember: &'b Remember) -> Result<()>
            = remember_insert_boxed;
        fn remember_cas['a, 'b](
            series: &'a str, expected_generation: i64, r: &'b Remember
        ) -> Result<bool> = remember_cas_boxed;
        fn remember_delete['a](series: &'a str) -> Result<()> = remember_delete_boxed;
        fn purge_expired[](now: i64) -> Result<u64> = purge_expired_boxed;
        fn apply['a](ops: &'a [Op]) -> Result<()> = apply_boxed;
    }
}

/// The bodies of the methods above.
impl Database {
    fn load_boxed<'a>(&'a self, sid: &'a str) -> BoxFuture<'a, Result<Option<Record>>> {
        Box::pin(async move {
            let row = raw::query::<(Option<String>, String, i64)>(
                "SELECT user_key, data, expires_at FROM loco_sessions WHERE id_hash = ?",
            )
            .portable()
            .bind(sid)
            .first()
            .on(&self.db)
            .await?;
            let Some((user, data, expires_at)) = row else {
                return Ok(None);
            };
            Ok(Some(Record {
                user,
                data: serde_json::from_str(&data)?,
                expires_at,
            }))
        })
    }

    fn insert_boxed<'a>(&'a self, sid: &'a str, record: &'a Record) -> BoxFuture<'a, Result<()>> {
        Box::pin(async move { insert(&self.db, sid, record).await })
    }

    fn insert_restored_boxed<'a>(
        &'a self,
        sid: &'a str,
        record: &'a Record,
        series: &'a str,
    ) -> BoxFuture<'a, Result<bool>> {
        Box::pin(async move {
            // One statement: the row exists only if the series still did when it
            // ran, so a revoke cannot slip in between a check and the insert.
            Ok(exec(
                &self.db,
                "INSERT INTO loco_sessions (id_hash, user_key, data, expires_at) SELECT ?, ?, ?, ? \
                 WHERE EXISTS (SELECT 1 FROM loco_remember_tokens WHERE series = ?)",
                [
                    sid.into(),
                    record.user.as_deref().into(),
                    json(record)?,
                    record.expires_at.into(),
                    series.into(),
                ],
            )
            .await?
                > 0)
        })
    }

    fn update_boxed<'a>(&'a self, sid: &'a str, record: &'a Record) -> BoxFuture<'a, Result<bool>> {
        Box::pin(async move { update(&self.db, sid, record).await })
    }

    fn delete_boxed<'a>(&'a self, sid: &'a str) -> BoxFuture<'a, Result<()>> {
        Box::pin(async move { delete(&self.db, sid).await })
    }

    fn revoke_user_boxed<'a>(&'a self, user: &'a str) -> BoxFuture<'a, Result<u64>> {
        Box::pin(async move {
            if own::in_block_on(&self.db) {
                return revoke(&self.db, user).await;
            }
            let txn = self.db.begin().await?;
            let revoked = revoke(&txn, user).await?;
            txn.commit().await?;
            Ok(revoked)
        })
    }

    fn remember_get_boxed<'a>(
        &'a self,
        series: &'a str,
    ) -> BoxFuture<'a, Result<Option<Remember>>> {
        Box::pin(async move {
            let row = raw::query::<(String, i64, i64, i64)>(
                "SELECT user_key, generation, rotated_at, expires_at FROM loco_remember_tokens \
             WHERE series = ?",
            )
            .portable()
            .bind(series)
            .first()
            .on(&self.db)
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
        })
    }

    fn remember_insert_boxed<'a>(
        &'a self,
        series: &'a str,
        remember: &'a Remember,
    ) -> BoxFuture<'a, Result<()>> {
        Box::pin(async move { remember_insert(&self.db, series, remember).await })
    }

    fn remember_cas_boxed<'a>(
        &'a self,
        series: &'a str,
        expected_generation: i64,
        r: &'a Remember,
    ) -> BoxFuture<'a, Result<bool>> {
        Box::pin(async move {
            Ok(exec(
                &self.db,
                "UPDATE loco_remember_tokens SET generation = ?, rotated_at = ?, expires_at = ? \
             WHERE series = ? AND generation = ?",
                [
                    r.generation.into(),
                    r.rotated_at.into(),
                    r.expires_at.into(),
                    series.into(),
                    expected_generation.into(),
                ],
            )
            .await?
                > 0)
        })
    }

    fn remember_delete_boxed<'a>(&'a self, series: &'a str) -> BoxFuture<'a, Result<()>> {
        Box::pin(async move { remember_delete(&self.db, series).await })
    }

    /// Best effort when a write calls it (a failure is logged), so inside an
    /// app's block it runs in a savepoint: a failed purge cannot abort the
    /// block on Postgres.
    fn purge_expired_boxed(&self, now: i64) -> BoxFuture<'_, Result<u64>> {
        Box::pin(async move {
            own::contained(&self.db, "session_purge", async || {
                let mut deleted = 0;
                for (table, key) in [
                    ("loco_sessions", "id_hash"),
                    ("loco_remember_tokens", "series"),
                ] {
                    deleted += exec(
                        &self.db,
                        &format!(
                            "DELETE FROM {table} WHERE {key} IN (SELECT {key} FROM {table} WHERE \
                         expires_at < ? LIMIT {PURGE_BATCH})"
                        ),
                        [now.into()],
                    )
                    .await?;
                }
                Ok(deleted)
            })
            .await
        })
    }

    /// All or nothing: a sign-out never leaves the remember series alive
    /// while the session is gone, or the other way round. Inside an app's
    /// block the block is the transaction, as Rails' nested blocks join.
    fn apply_boxed<'a>(&'a self, ops: &'a [Op]) -> BoxFuture<'a, Result<()>> {
        Box::pin(async move {
            if own::in_block_on(&self.db) {
                for op in ops {
                    run(&self.db, op).await?;
                }
                return Ok(());
            }
            let txn = self.db.begin().await?;
            for op in ops {
                run(&txn, op).await?;
            }
            txn.commit().await?;
            Ok(())
        })
    }
}
