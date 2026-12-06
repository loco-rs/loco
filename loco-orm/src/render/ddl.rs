//! DDL rendering entry points; all through `legacy::ddl` until S6 (D142).

use super::legacy::ddl as legacy;
use crate::ast::ddl::DdlOp;
use crate::error::{Dialect, Result};

pub fn quote(ident: &str) -> String {
    legacy::quote(ident)
}

pub fn short_name(name: &str) -> String {
    legacy::short_name(name)
}

pub fn render(op: &DdlOp, dialect: Dialect) -> Result<Vec<String>> {
    #[cfg(any(test, feature = "dual-render"))]
    {
        let ours = legacy::render(op, dialect);
        super::dual::check("ddl", dialect, op, &ours, || legacy::render(op, dialect))?;
        ours
    }
    #[cfg(not(any(test, feature = "dual-render")))]
    legacy::render(op, dialect)
}
