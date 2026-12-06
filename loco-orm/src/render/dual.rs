//! Dual-render comparison (D142, migration only): in debug builds with the `legacy-render`
//! feature, every `render::*` entry also runs the sea-query renderer in `legacy/` and compares.
//! A mismatch is appended as one JSON line to `$LOCO_ORM_DUAL_LOG` (when set) and returned as
//! an error, so the rendering test fails. Deleted in S7.

use std::fmt::Debug;
use std::io::Write as _;

use crate::ast::Statement;
use crate::error::{Dialect, Error, Result};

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
                // Debug, not `==`: NaN != NaN would be a false mismatch.
                .any(|(a, b)| format!("{a:?}") != format!("{b:?}"))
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

/// Record that `entry` fell back to legacy because a node is not ported yet: one JSON line
/// in `dual-fallback-<tier>.jsonl`, beside `$LOCO_ORM_DUAL_LOG` (`dual-<tier>.jsonl`).
pub(crate) fn fallback(entry: &'static str, dialect: Dialect, what: &'static str) {
    let Some(log) = std::env::var_os("LOCO_ORM_DUAL_LOG") else {
        return;
    };
    let log = std::path::PathBuf::from(log);
    let name = log
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("dual.jsonl");
    let name = match name.strip_prefix("dual-") {
        Some(rest) => format!("dual-fallback-{rest}"),
        None => format!("{name}.fallback"),
    };
    let line = serde_json::json!({
        "entry": entry,
        "dialect": format!("{dialect:?}"),
        "node": what,
    });
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(log.with_file_name(name))
    {
        let _ = f.write_all(format!("{line}\n").as_bytes());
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
    let log = std::env::var_os("LOCO_ORM_DUAL_LOG");
    check_to(log.as_deref(), entry, dialect, ast, ours, legacy)
}

fn check_to<T: Dual + Debug>(
    log: Option<&std::ffi::OsStr>,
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
    if let Some(path) = log {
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::Bind;

    fn stmt(sql: &str, binds: Vec<Bind>) -> Statement {
        Statement {
            sql: sql.into(),
            binds,
            reports: vec![],
            skip_cache: false,
        }
    }

    fn run(ours: Result<Statement>, legacy: Result<Statement>) -> (Result<()>, usize) {
        let path = std::env::temp_dir().join(format!(
            "dual-test-{}-{:?}.jsonl",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = std::fs::remove_file(&path);
        let r = check_to(
            Some(path.as_os_str()),
            "t",
            Dialect::Sqlite,
            &"ast",
            &ours,
            || legacy,
        );
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        let _ = std::fs::remove_file(&path);
        if let Some(line) = text.lines().next() {
            assert!(serde_json::from_str::<serde_json::Value>(line).is_ok());
        }
        (r, text.lines().count())
    }

    #[test]
    fn identical_is_ok_and_silent() {
        let (r, n) = run(Ok(stmt("a", vec![])), Ok(stmt("a", vec![])));
        assert!(r.is_ok());
        assert_eq!(n, 0);
    }

    #[test]
    fn different_ok_logs_one_line() {
        let (r, n) = run(Ok(stmt("a", vec![])), Ok(stmt("b", vec![])));
        assert!(r.is_err());
        assert_eq!(n, 1);
    }

    #[test]
    fn ok_vs_err_logs_one_line() {
        let (r, n) = run(Ok(stmt("a", vec![])), Err(Error::Configuration("x".into())));
        assert!(r.is_err());
        assert_eq!(n, 1);
        let (r, n) = run(Err(Error::Configuration("x".into())), Ok(stmt("a", vec![])));
        assert!(r.is_err());
        assert_eq!(n, 1);
    }

    #[test]
    fn nan_binds_are_not_a_mismatch() {
        let a = stmt("a", vec![Bind::F64(f64::NAN), Bind::F32(f32::NAN)]);
        let b = stmt("a", vec![Bind::F64(f64::NAN), Bind::F32(f32::NAN)]);
        let (r, n) = run(Ok(a), Ok(b));
        assert!(r.is_ok());
        assert_eq!(n, 0);
    }
}
