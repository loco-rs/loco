//! A pooler such as `PgBouncer` between the client and PostgreSQL.
//!
//! The driver parses a statement with one message and runs it with the next. In a pooler's
//! transaction mode another server process may answer the second one, and run what another client
//! parsed there. That is safe only when the pooler tracks prepared statements: it then gives each
//! one a name of its own on the server, and makes sure the process that runs it knows it.
use sqlx::Row as _;

use super::translate_for;
use crate::error::{Dialect, Error, Result};

/// A setting of our own among the startup options. `PgBouncer` passes no startup options on, so a
/// connection without it goes through a pooler.
pub const DIRECT: &str = "loco.direct";

/// What serves a connection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Route {
    /// The server process with this number, for as long as the connection lives.
    Process(i64),
    /// [`Route::Process`] behind a pooler in session mode, which dropped the startup options.
    Session(i64),
    /// Another process for each transaction, with prepared statements tracked by their names.
    Transaction,
}

impl Route {
    #[must_use]
    pub const fn pid(self) -> Option<i64> {
        match self {
            Self::Process(pid) | Self::Session(pid) => Some(pid),
            Self::Transaction => None,
        }
    }
}

const PROBE: &str = "SELECT 1 AS loco_pooler_probe";

const REFUSED: &str = "the database is behind a pooler (PgBouncer) that does not track prepared \
     statements. In its transaction mode a query could get the rows of another client, so Loco does \
     not connect. Either set `max_prepared_statements = 200` in PgBouncer 1.21 or later; or, if it \
     has `pool_mode = session`, say so with `session_pooler: true` next to the database's `uri` \
     (`ConnectOptions::session_pooler(true)`)";

/// What serves `conn`; `session` is the caller's word that a pooler runs in session mode.
///
/// # Errors
/// [`Error::Configuration`] for a pooler that would mix up the statements of its clients.
pub async fn route(conn: &mut sqlx::PgConnection, session: bool) -> Result<Route> {
    let failed = |error| translate_for(error, Dialect::Postgres, true);
    // Text sent as it is, here and below, is one message, which no pooler takes apart.
    let row = sqlx::raw_sql(
        "SELECT pg_backend_pid()::int8, current_setting('loco.direct', true) IS NOT DISTINCT FROM '1'",
    )
    .fetch_one(&mut *conn)
    .await
    .map_err(failed)?;
    let pid = row.try_get(0).map_err(failed)?;
    if row.try_get(1).map_err(failed)? {
        return Ok(Route::Process(pid));
    }
    if session {
        return Ok(Route::Session(pid));
    }
    if tracks_statements(conn).await.map_err(failed)? {
        Ok(Route::Transaction)
    } else {
        Err(Error::Configuration(REFUSED.to_owned()))
    }
}

/// Whether the server knows our statement by another name than the driver gave it. In one
/// transaction, so one server process answers it all.
async fn tracks_statements(
    conn: &mut sqlx::PgConnection,
) -> std::result::Result<bool, sqlx::Error> {
    sqlx::raw_sql("BEGIN").execute(&mut *conn).await?;
    let sent = sqlx::query(PROBE).execute(&mut *conn).await;
    let tracked = match sent {
        Ok(_) => {
            let known = format!(
                "SELECT count(*) FILTER (WHERE name LIKE 'sqlx%') = 0 AND count(*) > 0 \
                 FROM pg_prepared_statements WHERE statement = {}",
                crate::render::quote::text(PROBE)
            );
            let row = sqlx::raw_sql(sqlx::AssertSqlSafe(known))
                .fetch_one(&mut *conn)
                .await?;
            row.try_get(0)?
        }
        // The name is taken, by another client.
        Err(sqlx::Error::Database(_)) => false,
        Err(error) => return Err(error),
    };
    sqlx::raw_sql("ROLLBACK").execute(conn).await?;
    Ok(tracked)
}
