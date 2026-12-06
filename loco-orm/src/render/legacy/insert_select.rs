//! `INSERT INTO table (columns) SELECT …`.

use sea_query as sq;
use sq::Alias;

use super::{finish, select_statement};
use crate::ast::{SelectAst, Statement};
use crate::error::{Dialect, Error, Result};

/// Render an `INSERT … SELECT`: the select's rows go into `columns`, one select
/// expression per column.
pub fn insert_select(
    table: &'static str,
    columns: &[&'static str],
    select: &SelectAst,
    dialect: Dialect,
) -> Result<Statement> {
    let mut st = sq::InsertStatement::new();
    st.into_table(Alias::new(table));
    st.columns(columns.iter().map(|c| Alias::new(*c)));
    st.select_from(select_statement(select, dialect)?)
        .map_err(|e| Error::Configuration(format!("cannot build INSERT … SELECT: {e}")))?;
    build!(st, dialect)
}
