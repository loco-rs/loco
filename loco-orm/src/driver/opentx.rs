//! An open transaction on a pooled connection, with `BEGIN`, `COMMIT` and `ROLLBACK` sent as
//! text of our own. sqlx's `Transaction` sends a fixed `COMMIT` / `ROLLBACK`, so the query-log
//! comment Rails puts on every statement of a transaction (`COMMIT /*application:blog*/`)
//! could not reach them. This owns the connection instead: a transaction that is
//! dropped before it ended rolls back on a task of its own (or, with no runtime to run it on,
//! its connection is closed), so it never goes back to the pool open.

macro_rules! open_tx {
    ($feature:literal, $name:ident, $lease:ty, $conn:ty) => {
        #[cfg(feature = $feature)]
        pub struct $name {
            conn: Option<$lease>,
            ended: bool,
            /// The client deadline and the pool's "a connection failed its deadline" flag: a
            /// rollback after a drop meets a dead path as the statements did, so it is bounded
            /// by the same deadline and closes the connection when it is missed.
            deadline: Option<super::Deadline>,
        }

        #[cfg(feature = $feature)]
        impl $name {
            /// Send `sql` (the `BEGIN`) on `conn`. If it fails the connection goes back to the
            /// pool as it was.
            pub(super) async fn begin(
                conn: $lease,
                sql: String,
                deadline: Option<super::Deadline>,
            ) -> Result<Self, sqlx::Error> {
                // Owned before the `BEGIN` goes out: a caller dropped while it is in flight
                // still rolls back instead of handing the pool a connection that began.
                let mut tx = Self {
                    conn: Some(conn),
                    ended: false,
                    deadline,
                };
                let sent = match super::statement_text(sql) {
                    Ok(sql) => sqlx::raw_sql(sql).execute(&mut *tx).await,
                    Err(e) => Err(e),
                };
                if let Err(e) = sent {
                    tx.ended = true;
                    return Err(e);
                }
                Ok(tx)
            }

            /// The pool slot this transaction's connection is checked out of.
            pub(super) fn slot(&self) -> u64 {
                self.conn.as_ref().map_or(0, super::slots::LeaseOps::id)
            }

            /// Close the connection without a word instead of rolling back (a connection Rails removes
            /// from the pool): its slot leaves the pool.
            pub(super) fn throw_away(mut self) {
                self.ended = true;
                if let Some(mut conn) = self.conn.take() {
                    conn.discard();
                }
            }

            /// Send `sql` (`COMMIT` or `ROLLBACK`, with its comment). The transaction counts as
            /// ended when the statement succeeds; if it fails the drop rolls back.
            pub(super) async fn end(mut self, sql: String) -> Result<(), sqlx::Error> {
                let Some(conn) = self.conn.as_mut() else {
                    return Ok(());
                };
                let commit = sql.starts_with("COMMIT");
                let sent = match super::statement_text(sql) {
                    Ok(sql) => sqlx::raw_sql(sql).execute(&mut **conn).await,
                    Err(e) => Err(e),
                };
                if let Err(e) = sent {
                    // Rails: a `COMMIT` that raises is followed by `rollback_db_transaction`
                    // (SQLite keeps the transaction open after a deferred-constraint failure; the
                    // server answers "no transaction" where it has already ended it).
                    if commit && sqlx::raw_sql("ROLLBACK").execute(&mut **conn).await.is_ok() {
                        self.ended = true;
                    }
                    return Err(e);
                }
                self.ended = true;
                Ok(())
            }
        }

        #[cfg(feature = $feature)]
        impl $name {
            /// Roll back a transaction its caller dropped, as the drop does, and wait for it.
            pub(super) async fn abandon(mut self) {
                if self.ended {
                    return;
                }
                if let Some(conn) = self.conn.take() {
                    Self::undo(conn, self.deadline.take()).await;
                }
            }

            /// `ROLLBACK` on `conn`, whatever it was doing; a connection that does not answer is closed.
            async fn undo(mut conn: $lease, deadline: Option<super::Deadline>) {
                // The database answering "no transaction is open" is fine (the
                // `BEGIN` never went out); a lost or silent connection is not kept.
                //
                // A statement cancelled mid-flight leaves its reply unread: the
                // connection drains it before it sends anything, and that stale
                // error can come back as this call's own `Err(Database)` with the
                // `ROLLBACK` not yet sent (the transaction is still aborted). Only an
                // `Ok` proves the rollback ran, so a database error is answered with
                // one more attempt, which then runs on a drained connection.
                let mut kept = false;
                for _ in 0..2 {
                    let run = sqlx::raw_sql("ROLLBACK").execute(&mut *conn);
                    let answer = match &deadline {
                        Some((limit, _)) => tokio::time::timeout(*limit, run)
                            .await
                            .unwrap_or(Err(sqlx::Error::PoolTimedOut)),
                        None => run.await,
                    };
                    match answer {
                        Ok(_) => {
                            kept = true;
                            break;
                        }
                        Err(sqlx::Error::Database(_)) => kept = true,
                        Err(_) => {
                            kept = false;
                            break;
                        }
                    }
                }
                if !kept {
                    if let Some((_, lost)) = &deadline {
                        lost.store(true, std::sync::atomic::Ordering::Relaxed);
                    }
                    conn.discard();
                }
            }
        }

        #[cfg(feature = $feature)]
        impl std::ops::Deref for $name {
            type Target = $conn;
            fn deref(&self) -> &$conn {
                // reason: `conn` is taken only by `commit`/`rollback`/`throw_away`, which consume `self`.
                self.conn.as_deref().expect("a live transaction connection")
            }
        }

        #[cfg(feature = $feature)]
        impl std::ops::DerefMut for $name {
            fn deref_mut(&mut self) -> &mut $conn {
                // reason: as for `Deref`.
                self.conn
                    .as_deref_mut()
                    .expect("a live transaction connection")
            }
        }

        #[cfg(feature = $feature)]
        impl Drop for $name {
            fn drop(&mut self) {
                if self.ended {
                    return;
                }
                let Some(mut conn) = self.conn.take() else {
                    return;
                };
                let deadline = self.deadline.take();
                match tokio::runtime::Handle::try_current() {
                    Ok(runtime) => {
                        runtime.spawn(Self::undo(conn, deadline));
                    }
                    Err(_) => conn.discard(),
                }
            }
        }
    };
}

open_tx!(
    "sqlite",
    SqliteTx,
    super::SqliteLease,
    sqlx::SqliteConnection
);
open_tx!("postgres", PgTx, super::PgLease, sqlx::PgConnection);

#[cfg(feature = "sqlite")]
impl SqliteTx {
    /// The driver bits of the pool this transaction's connection came from.
    pub(super) fn marks(&self) -> Option<&std::sync::atomic::AtomicU8> {
        self.conn.as_ref().map(super::SqliteLease::marks)
    }
}
