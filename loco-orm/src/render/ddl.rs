//! DDL rendering entry points; all through `legacy::ddl` until S6 (D142).

use super::legacy::ddl as legacy;
use crate::ast::ddl::{ColType, DdlOp, Precision};
use crate::error::{Dialect, Result};
use crate::types::Bind;

pub fn quote(ident: &str) -> String {
    legacy::quote(ident)
}

#[allow(dead_code)]
pub fn quote_table(name: &str) -> String {
    legacy::quote_table(name)
}

pub fn short_name(name: &str) -> String {
    legacy::short_name(name)
}

#[allow(dead_code)]
pub fn literal(bind: &Bind, dialect: Dialect) -> Result<String> {
    legacy::literal(bind, dialect)
}

#[allow(dead_code)]
pub fn type_sql(ty: &ColType, precision: Precision, dialect: Dialect) -> Result<String> {
    legacy::type_sql(ty, precision, dialect)
}

pub fn render(op: &DdlOp, dialect: Dialect) -> Result<Vec<String>> {
    #[cfg(debug_assertions)]
    {
        let ours = legacy::render(op, dialect);
        super::dual::check("ddl", dialect, op, &ours, || legacy::render(op, dialect))?;
        ours
    }
    #[cfg(not(debug_assertions))]
    legacy::render(op, dialect)
}
