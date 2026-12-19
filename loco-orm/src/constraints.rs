//! `SET CONSTRAINTS` (PostgreSQL): move deferrable constraints between `DEFERRED` and
//! `IMMEDIATE` for the rest of the transaction (Rails `set_constraints`).
//!
//! ```
//! # use loco_orm::prelude::*; use loco_orm::constraints::*; async fn run(db: &Db) -> Result<()> {
//! db.transaction(async |tx| {
//!     set_constraints(tx, ConstraintMode::Deferred, &[]).await?;       // ALL
//!     set_constraints(tx, ConstraintMode::Immediate, &["authors_fk"]).await?;
//!     Ok::<_, Error>(())
//! }).await?;
//! # Ok(()) }
//! ```

use crate::error::{Dialect, Error, Result};
use crate::exec::Primary;
use crate::raw;
use crate::render::ddl::quote;

/// When a deferrable constraint is checked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConstraintMode {
    /// At commit.
    Deferred,
    /// At the end of each statement.
    Immediate,
}

/// The `SET CONSTRAINTS` text: `ALL` when `names` is empty, else the quoted names.
#[must_use]
pub fn set_constraints_sql(mode: ConstraintMode, names: &[&str]) -> String {
    let which = if names.is_empty() {
        "ALL".to_owned()
    } else {
        names
            .iter()
            .map(|n| quote(n))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let mode = match mode {
        ConstraintMode::Deferred => "DEFERRED",
        ConstraintMode::Immediate => "IMMEDIATE",
    };
    format!("SET CONSTRAINTS {which} {mode}")
}

/// Defer or tighten constraints (all of them when `names` is empty). Only constraints
/// declared `DEFERRABLE` change; a foreign key that is not is checked at each statement
/// regardless. It lasts to the end of the transaction. `Error::Unsupported` on SQLite.
///
/// # Errors
///
/// `Error::Unsupported` on SQLite; the server's error otherwise (for example an unknown
/// constraint name).
pub async fn set_constraints<E: Primary>(
    db: &E,
    mode: ConstraintMode,
    names: &[&str],
) -> Result<()> {
    if db.dialect() != Dialect::Postgres {
        return Err(Error::Unsupported {
            feature: "set_constraints",
            dialect: db.dialect(),
        });
    }
    raw::execute(&set_constraints_sql(mode, names))
        .__in_run(db)
        .await?;
    Ok(())
}
