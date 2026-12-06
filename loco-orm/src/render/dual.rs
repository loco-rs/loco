//! Dual-render comparison (D142, migration only): in debug builds with the `legacy-render`
//! feature, every `render::*` entry also runs the sea-query renderer in `legacy/` and compares.
//! A mismatch is appended as one JSON line to `$LOCO_ORM_DUAL_LOG` (when set) and returned as
//! an error, so the rendering test fails. Deleted in S7.

use std::fmt::Debug;
use std::io::Write as _;

use crate::ast::Statement;
use crate::error::{Dialect, Error, Result};

/// Render-internal outcome of a ported writer: `NotPorted` falls back to legacy.
#[allow(dead_code)]
pub(crate) enum W {
    Fail(Error),
    NotPorted(&'static str),
}

/// Equality of two renderings; `None` means identical.
pub(crate) trait Dual {
    fn same(&self, other: &Self) -> Option<String>;
}

impl Dual for Statement {
    fn same(&self, other: &Self) -> Option<String> {
        if self.sql != other.sql {
            return Some("sql".into());
        }
        if self.binds.len() != other.binds.len()
            || self
                .binds
                .iter()
                .zip(&other.binds)
                .any(|(a, b)| a != b || format!("{a:?}") != format!("{b:?}"))
        {
            return Some("binds".into());
        }
        if self.reports != other.reports {
            return Some("reports".into());
        }
        if self.skip_cache != other.skip_cache {
            return Some("skip_cache".into());
        }
        None
    }
}

impl Dual for Vec<String> {
    fn same(&self, other: &Self) -> Option<String> {
        (self != other).then(|| "ddl".into())
    }
}

fn describe<T: Debug>(r: &Result<T>) -> String {
    match r {
        Ok(v) => format!("{v:?}"),
        Err(e) => format!("error[{}]: {e}", e.label()),
    }
}

/// Compare `ours` with a fresh legacy rendering.
pub(crate) fn check<T: Dual + Debug>(
    entry: &'static str,
    dialect: Dialect,
    ast: &dyn Debug,
    ours: &Result<T>,
    legacy: impl FnOnce() -> Result<T>,
) -> Result<()> {
    let theirs = legacy();
    let diff = match (ours, &theirs) {
        (Ok(a), Ok(b)) => a.same(b),
        (Err(a), Err(b)) => (a.label() != b.label()).then(|| "error code".to_string()),
        _ => Some("ok vs err".to_string()),
    };
    let Some(what) = diff else { return Ok(()) };
    if let Some(path) = std::env::var_os("LOCO_ORM_DUAL_LOG") {
        let line = serde_json::json!({
            "entry": entry,
            "dialect": format!("{dialect:?}"),
            "differs": what,
            "ast": format!("{ast:?}"),
            "ours": describe(ours),
            "legacy": describe(&theirs),
        });
        if let Ok(mut f) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
        {
            // One write call per line: O_APPEND keeps concurrent test processes' lines whole.
            let _ = f.write_all(format!("{line}\n").as_bytes());
        }
    }
    Err(Error::Configuration(format!(
        "dual render mismatch in {entry} ({what})"
    )))
}
