//! An open transaction on a pooled connection, with `BEGIN`, `COMMIT` and `ROLLBACK` sent as
//! text of our own. sqlx's `Transaction` sends a fixed `COMMIT` / `ROLLBACK`, so the query-log
//! comment Rails puts on every statement of a transaction (`COMMIT /*application:blog*/`)
//! could not reach them. This owns the connection instead: a transaction that is
//! dropped before it ended rolls back on a task of its own (or, with no runtime to run it on,
//! its connection is closed), so it never goes back to the pool open.

/// Send one statement of our own (`BEGIN`, `COMMIT`, `ROLLBACK`), cancelled when the caller is dropped.
async fn send<C>(
    conn: &mut super::slots::Lease<C>,
    sql: super::ControlText,
) -> Result<(), sqlx::Error>
where
    C: super::slots::SlotConn + super::Raw,
{
    let mut on = conn.flight().brief(true);
    let out = on.raw_sql(sql).await;
    on.land(match &out {
        Ok(()) | Err(sqlx::Error::Database(_)) => super::slots::End::Answered,
        Err(_) => super::slots::End::Lost,
    });
    out
}

/// Whether SQLite refused a `ROLLBACK` because no transaction is open (PostgreSQL warns and answers `Ok`).
/// That connection is clean, and an in-memory database would go with it. `SqliteLink` answers `Ok` for most of these itself.
fn nothing_open(refused: &dyn sqlx::error::DatabaseError) -> bool {
    refused.message().contains("no transaction is active")
}

macro_rules! open_tx {
    ($feature:literal, $name:ident, $lease:ty, $conn:ty, $place:ty) => {
        #[cfg(feature = $feature)]
        pub struct $name {
            conn: Option<$lease>,
            ended: bool,
            /// The `BEGIN` is not answered: a caller dropped now leaves a connection the pool does not keep (Rails
            /// removes it from the pool), rolled back or not.
            beginning: bool,
            /// The client deadline and the pool's "a connection failed its deadline" flag: a
            /// rollback after a drop meets a dead path as the statements did, so it is bounded
            /// by the same deadline and closes the connection when it is missed.
            deadline: Option<super::Deadline>,
            /// What the transaction holds until its `COMMIT` or `ROLLBACK` is through.
            place: $place,
        }

        #[cfg(feature = $feature)]
        impl $name {
            /// Send `sql` (the `BEGIN`) on `conn`. If it fails the connection goes back to the
            /// pool as it was. `keep`: the connection is the database, so it stays whatever happens.
            pub(super) async fn begin(
                conn: $lease,
                sql: super::ControlText,
                deadline: Option<super::Deadline>,
                place: $place,
                keep: bool,
            ) -> Result<Self, sqlx::Error> {
                // Owned before the `BEGIN` goes out: a caller dropped while it is in flight
                // still rolls back instead of handing the pool a connection that began.
                let mut tx = Self {
                    conn: Some(conn),
                    ended: false,
                    beginning: !keep,
                    deadline,
                    place,
                };
                let Some(conn) = tx.conn.as_mut() else {
                    return Ok(tx);
                };
                if let Err(e) = send(conn, sql).await {
                    tx.ended = true;
                    return Err(e);
                }
                tx.beginning = false;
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
            pub(super) async fn end(mut self, sql: super::ControlText) -> Result<(), sqlx::Error> {
                let Some(conn) = self.conn.as_mut() else {
                    return Ok(());
                };
                let commit = sql.starts_with("COMMIT");
                if let Err(e) = send(conn, sql).await {
                    // Rails: a `COMMIT` that raises is followed by `rollback_db_transaction`
                    // (SQLite keeps the transaction open after a deferred-constraint failure; the
                    // server answers "no transaction" where it has already ended it).
                    if commit && Box::pin(send(conn, "ROLLBACK".into())).await.is_ok() {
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
                if let Some(mut conn) = self.conn.take() {
                    // A statement its caller left running is stopped first; a connection that
                    // cannot be used again is closed, and the server rolls back.
                    if conn.is_adrift() && !conn.recover().await {
                        return;
                    }
                    let place = std::mem::take(&mut self.place);
                    Self::undo(conn, self.deadline.take(), place, self.beginning).await;
                }
            }

            /// `ROLLBACK` on `conn`, whatever it was doing; a connection that does not answer is closed.
            async fn undo(
                mut conn: $lease,
                deadline: Option<super::Deadline>,
                _place: $place,
                leaves: bool,
            ) {
                // The database answering "no transaction is open" is fine (the
                // `BEGIN` never went out); a lost or silent connection is not kept.
                //
                // A statement cancelled mid-flight leaves its reply unread: the
                // connection drains it before it sends anything, and that stale
                // error can come back as this call's own `Err(Database)` with the
                // `ROLLBACK` not yet sent (the transaction is still aborted). Only an
                // `Ok` proves the rollback ran, so a database error is answered with
                // one more attempt, which then runs on a drained connection. Refused again,
                // the transaction may still be open, and the connection is closed.
                // This future is dropped half-way when its runtime shuts down.
                conn.set_unfinished(true);
                let (mut kept, mut silent) = (false, false);
                for _ in 0..2 {
                    let run = super::Raw::raw_sql(&mut *conn, "ROLLBACK".into());
                    let answer = match &deadline {
                        Some((limit, _)) => tokio::time::timeout(*limit, run)
                            .await
                            .unwrap_or(Err(sqlx::Error::PoolTimedOut)),
                        None => run.await,
                    };
                    match answer {
                        Ok(()) => {
                            kept = true;
                            break;
                        }
                        Err(sqlx::Error::Database(e)) if nothing_open(&*e) => {
                            kept = true;
                            break;
                        }
                        Err(sqlx::Error::Database(_)) => {}
                        Err(_) => {
                            silent = true;
                            break;
                        }
                    }
                }
                conn.set_unfinished(false);
                if silent {
                    if let Some((_, lost)) = &deadline {
                        lost.store(true, std::sync::atomic::Ordering::Relaxed);
                    }
                }
                if leaves || !kept {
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
                if conn.is_adrift() {
                    // A statement is still running: the lease stops it and closes the connection,
                    // and the server rolls back.
                    return;
                }
                match tokio::runtime::Handle::try_current() {
                    Ok(runtime) => {
                        // A runtime that is shutting down drops the rollback before it begins.
                        conn.set_unfinished(true);
                        let place = std::mem::take(&mut self.place);
                        runtime.spawn(Self::undo(conn, deadline, place, self.beginning));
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
    super::SqliteLink,
    super::write_queue::Writer
);
open_tx!("postgres", PgTx, super::PgLease, super::PgLink, ());

#[cfg(feature = "sqlite")]
impl SqliteTx {
    /// The driver bits of the pool this transaction's connection came from.
    pub(super) fn marks(&self) -> Option<&std::sync::atomic::AtomicU8> {
        self.conn.as_ref().map(super::SqliteLease::marks)
    }

    /// Its connection, for a word to it that is no statement of the transaction.
    pub(super) fn link(&mut self) -> &mut super::SqliteLink {
        self
    }

    /// Its connection's place among the writers.
    pub(super) const fn place(&mut self) -> &mut super::write_queue::Writer {
        &mut self.place
    }
}

#[cfg(feature = "postgres")]
impl PgTx {
    /// The connection, for a statement of this transaction.
    pub(super) const fn lease(&mut self) -> Option<&mut super::PgLease> {
        self.conn.as_mut()
    }
}

#[cfg(all(test, feature = "sqlite"))]
mod tests {
    use sqlx::Connection as _;

    #[tokio::test]
    #[allow(clippy::unwrap_used)]
    async fn sqlite_says_that_nothing_is_open() {
        let mut conn = sqlx::SqliteConnection::connect("sqlite::memory:")
            .await
            .unwrap();
        let refused = async |conn: &mut sqlx::SqliteConnection, sql: &'static str| {
            let sent = sqlx::raw_sql(sql).execute(conn).await;
            super::nothing_open(sent.unwrap_err().as_database_error().unwrap())
        };
        assert!(refused(&mut conn, "ROLLBACK").await);
        assert!(!refused(&mut conn, "ROLLBACX").await);
    }
}
