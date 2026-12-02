//! Raw SQL (SPEC §4.12): the escape hatch for statements the typed API does not
//! cover. The text is sent as written, with the dialect's own placeholders (`?` on
//! SQLite, `$1` on PostgreSQL); values are always binds.
// TODO(spec §4.12): raw fragments inside typed conditions and typed raw results.
// TODO(spec §10): migrations; until then schema statements go through here.

use crate::ast::Statement;
use crate::error::Result;
use crate::exec::Primary;
use crate::types::{Bind, SqlType};

/// A raw statement and its binds.
#[derive(Clone, Debug)]
pub struct RawSql {
    sql: String,
    binds: Vec<Bind>,
}

/// Start a raw statement.
pub fn sql(text: impl Into<String>) -> RawSql {
    RawSql {
        sql: text.into(),
        binds: Vec::new(),
    }
}

impl RawSql {
    /// Bind the next placeholder.
    #[allow(clippy::needless_pass_by_value)]
    pub fn bind<T: SqlType>(mut self, value: T) -> Self {
        self.binds.push(value.to_bind());
        self
    }

    /// Bind NULL of the type of `T` to the next placeholder.
    #[must_use]
    pub fn bind_null<T: SqlType>(mut self) -> Self {
        self.binds.push(Bind::Null(T::LOGICAL));
        self
    }

    /// Run the statement and return the number of affected rows. A statement that
    /// may write needs the primary: this does not compile on a `Replica`.
    pub async fn execute<E: Primary>(self, db: &E) -> Result<u64> {
        db.__execute(Statement {
            sql: self.sql,
            binds: self.binds,
        })
        .await
    }
}

/// Run one statement without binds and return the number of affected rows.
pub async fn execute<E: Primary>(text: &str, db: &E) -> Result<u64> {
    sql(text).execute(db).await
}
