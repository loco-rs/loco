//! The pass criteria of PLAN 5A.5 applied to one observation.
use std::time::Duration;

use crate::fixture;
use crate::ops::{self, Op};
use crate::rig::{Observed, Outcome, Rig};
use crate::rows::Row;
use loco_orm::prelude::Db;

/// Variants the spec proposes that may not exist yet: a row passes with the fallback and the
/// finding is reported as "typed error missing" (S3).
const PROPOSED: [&str; 5] = [
    "ExclusionViolation",
    "ReadOnly",
    "PoolClosed",
    "MigrationLocked",
    "MigrationDirty",
];

pub fn snake(v: &str) -> String {
    let mut out = String::new();
    for (i, c) in v.chars().enumerate() {
        if c.is_ascii_uppercase() {
            if i > 0 {
                out.push('_');
            }
            out.push(c.to_ascii_lowercase());
        } else {
            out.push(c);
        }
    }
    out
}

#[derive(Default)]
pub struct Findings {
    pub fails: Vec<String>,
    pub notes: Vec<String>,
}

impl Findings {
    pub fn fail(&mut self, s: impl Into<String>) {
        self.fails.push(s.into());
    }
}

/// Criteria 1, 2, 3 and 5 of one run; `bound` is how long it may take.
pub async fn check_run(
    f: &mut Findings,
    row: &Row,
    op: &Op,
    obs: &Observed,
    bound: Duration,
    rig: &Rig,
) {
    // 1 and 2
    match &obs.outcome {
        Outcome::Panic(m) => f.fail(format!("1: panic: {m}")),
        Outcome::Hang => f.fail(format!("2: no end within {bound:?}")),
        _ => {}
    }
    if obs.elapsed > bound && !matches!(obs.outcome, Outcome::Hang) {
        f.fail(format!("2: took {:?}, bound {bound:?}", obs.elapsed));
    }
    // 3
    match &obs.outcome {
        Outcome::Ok(rows) => {
            if !row.errors.is_empty() && !row.may_succeed {
                f.fail(format!("3: succeeded; expected one of {:?}", row.errors));
            }
            if op.expect_rows > 0 && *rows != op.expect_rows {
                f.fail(format!(
                    "5: read returned {rows} rows, expected {}",
                    op.expect_rows
                ));
            }
        }
        Outcome::Err(e) => check_error(f, row, e),
        _ => {}
    }
    // 5: the footprint is all or nothing, and matches the result.
    let (have, total) = ops::footprint(&rig.direct, op).await;
    let ok = matches!(obs.outcome, Outcome::Ok(_));
    let want_full = ok;
    if total > 0 && !matches!(obs.outcome, Outcome::Hang | Outcome::Panic(_)) {
        let state = row.state.as_str();
        let full = have == total;
        let none = have == 0;
        let pass = if want_full {
            full
        } else {
            match state {
                "not-applied" | "matches-result" => none,
                "either" | "partial-reported" => full || none,
                "applied" => full,
                _ => full || none,
            }
        };
        if !pass {
            f.fail(format!(
                "5: footprint {have}/{total} after {} (state {state})",
                if ok { "success" } else { "an error" }
            ));
        }
    } else if total > 0 && have != 0 && have != total {
        f.fail(format!("5: footprint {have}/{total} (partial)"));
    }
}

/// Criterion 3 for one error: a listed variant, `is_retryable()` and outcome-unknown as the row says.
pub fn check_error(f: &mut Findings, row: &Row, e: &loco_orm::prelude::Error) {
    let label = e.label();
    let allowed: Vec<String> = row.errors.iter().map(|v| snake(v)).collect();
    if row.errors.is_empty() {
        f.fail(format!(
            "3: failed with {label} ({e}); the row must succeed"
        ));
    } else if !allowed.iter().any(|a| a == label) {
        let fallback =
            label == "database" && row.errors.iter().any(|v| PROPOSED.contains(&v.as_str()));
        if fallback {
            f.notes.push(format!(
                "typed error missing (S3): {label} where {:?} is proposed",
                row.errors
            ));
        } else {
            f.fail(format!(
                "3: error {label} ({e}); expected one of {:?}",
                row.errors
            ));
        }
    }
    if !row.errors.is_empty() {
        if e.is_retryable() != row.retryable {
            f.fail(format!(
                "3: is_retryable() = {}, row says {}",
                e.is_retryable(),
                row.retryable
            ));
        }
        if row.outcome_unknown && !e.outcome_unknown() {
            f.fail("3: the error does not say the outcome is unknown");
        }
    }
}

/// Criteria 4, 6 and 7 after the scenario.
pub async fn check_after(f: &mut Findings, rig: &Rig, through: &Db) {
    for v in fixture::invariant_violations(&rig.direct).await {
        f.fail(format!("4: {v}"));
    }
    if let Err(e) = crate::rig::recovered(rig, through).await {
        f.fail(e);
    }
}
