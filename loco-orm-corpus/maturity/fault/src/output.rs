//! The three output files of INSTRUMENTS.md: result.json, findings.jsonl, traces.jsonl.
use std::collections::HashMap;
use std::path::PathBuf;
use std::time::Duration;

use loco_orm::error::Dialect;
use serde_json::{json, Value};

#[allow(dead_code)]
pub struct Case {
    pub id: String,
    /// The E value of a fault row; `None` for a cancellation row.
    pub e: Option<String>,
    pub cancel: bool,
    pub index: usize,
    pub repeat: usize,
    pub fails: Vec<String>,
    pub notes: Vec<String>,
    pub observed: String,
}

pub struct Out {
    dialect: String,
    round: i64,
    seed: String,
    dir: PathBuf,
    pub matrix: String,
    run: usize,
    findings: Vec<Value>,
    traces: Vec<(Value, usize)>,
    trace_at: HashMap<String, usize>,
}

impl Out {
    pub fn new(dialect: &str, round: i64, seed: &str, dir: PathBuf) -> Out {
        Out {
            dialect: dialect.into(),
            round,
            seed: seed.into(),
            dir,
            matrix: "loco-orm-corpus/maturity/faults.toml".into(),
            run: 0,
            findings: Vec::new(),
            traces: Vec::new(),
            trace_at: HashMap::new(),
        }
    }

    pub fn case(&mut self, c: Case) {
        self.run += 1;
        let ok = c.fails.is_empty();
        let mut line = json!({
            "run": format!("round-{}", self.round), "step": c.id,
            "F": [], "D": [format!("D.{}", self.dialect)], "S": [], "C": [], "E": [], "A": [],
            "outcome": if ok { "pass" } else { "fail" },
        });
        if let Some(e) = &c.e {
            line["E"] = json!([format!("E.{e}")]);
        }
        if c.cancel {
            line["C"] = json!(["C.cancel"]);
        }
        let key = line.to_string();
        match self.trace_at.get(&key) {
            Some(&i) => self.traces[i].1 += 1,
            None => {
                self.trace_at.insert(key, self.traces.len());
                self.traces.push((line.clone(), 1));
            }
        }
        if ok {
            return;
        }
        let name = format!("{}-r{}", c.id, c.repeat);
        let case_file = format!("cases/{}-{}-r{}.json", self.dialect, c.id, c.repeat);
        let case = json!({
            "row": c.id, "dialect": self.dialect, "seed": self.seed, "case": c.index,
            "repeat": c.repeat, "matrix": self.matrix, "observed": c.observed, "fails": c.fails,
        });
        std::fs::create_dir_all(self.dir.join("cases")).ok();
        std::fs::write(
            self.dir.join(&case_file),
            serde_json::to_string_pretty(&case).unwrap(),
        )
        .unwrap();
        let hard = c.fails.iter().any(|m| {
            [
                "panic",
                "hang",
                "invariant",
                "idle in transaction",
                "bound",
                "half",
            ]
            .iter()
            .any(|w| m.to_lowercase().contains(w))
        });
        let mut cells = json!({"D": [format!("D.{}", self.dialect)]});
        if let Some(e) = &c.e {
            cells["E"] = json!([format!("E.{e}")]);
        }
        if c.cancel {
            cells["C"] = json!(["C.cancel"]);
        }
        self.findings.push(json!({
            "id": format!("fault-{}-{name}", self.dialect),
            "instrument": if c.cancel { "cancel" } else { "fault" },
            "dialect": self.dialect, "seed": self.seed, "case": c.index, "cells": cells,
            "severity_hint": if hard { "S1" } else { "S2" },
            "summary": format!("{}: observed {}; {}", c.id, c.observed, c.fails.join("; ")),
            "replay": format!("run --replay {case_file} --dialect {}", self.dialect),
            "case_file": case_file,
        }));
    }

    /// Writes the files and returns the number of failing cases.
    pub fn write(&self, version: &str, volume: Value, seconds: f64, truncated: bool) -> usize {
        std::fs::create_dir_all(&self.dir).unwrap();
        let lines = |v: Vec<Value>| v.iter().map(|x| format!("{x}\n")).collect::<String>();
        std::fs::write(
            self.dir.join("findings.jsonl"),
            lines(self.findings.clone()),
        )
        .unwrap();
        let traces = self.traces.iter().map(|(t, n)| {
            let mut t = t.clone();
            if *n > 1 {
                t["count"] = json!(n);
            }
            t
        });
        std::fs::write(self.dir.join("traces.jsonl"), lines(traces.collect())).unwrap();
        let result = json!({
            "instrument": "fault", "dialect": self.dialect, "round": self.round, "seed": self.seed,
            "version": version, "volume": volume, "units": self.run, "cases_run": self.run,
            "cases_failed": self.findings.len(), "seconds": seconds, "truncated": truncated,
        });
        std::fs::write(
            self.dir.join("result.json"),
            serde_json::to_string_pretty(&result).unwrap(),
        )
        .unwrap();
        self.findings.len()
    }
}

/// `--self-test`: no database, no network. Checks the writers and runs the SQLite `none` rows.
pub async fn self_test() -> i32 {
    let dir = std::env::temp_dir().join(format!("mi_fault_selftest_{}", std::process::id()));
    std::fs::remove_dir_all(&dir).ok();
    let mut out = Out::new("sqlite", 0, "0123456789abcdef", dir.clone());
    for (i, fails) in [vec![], vec!["panic in the transaction body".to_owned()]]
        .into_iter()
        .enumerate()
    {
        out.case(Case {
            id: format!("FLT.synthetic.{i}"),
            e: Some("none".into()),
            cancel: false,
            index: i + 1,
            repeat: 0,
            fails,
            notes: vec![],
            observed: "synthetic".into(),
        });
    }
    let n = out.write("self-test", json!({}), 0.0, false);
    let read = |f: &str| std::fs::read_to_string(dir.join(f)).unwrap();
    let findings = read("findings.jsonl");
    let bad = n != 1
        || findings.lines().count() != 1
        || !findings.contains("\"severity_hint\":\"S1\"")
        || read("traces.jsonl").lines().count() != 2
        || !dir
            .join("cases")
            .join("sqlite-FLT.synthetic.1-r0.json")
            .exists();
    std::fs::remove_dir_all(&dir).ok();
    if bad {
        eprintln!("fault self-test: writers produced unexpected output");
        return 1;
    }
    // The runner itself on real SQLite rows.
    let table = crate::rows::load("loco-orm-corpus/maturity/faults.toml");
    let env = crate::rig::Env {
        pg_url: None,
        dir: std::env::temp_dir().join(format!("mi_fault_selftest_db_{}", std::process::id())),
        bound: Duration::from_secs(table.bound_seconds),
        seq: Default::default(),
    };
    std::fs::create_dir_all(&env.dir).unwrap();
    let mut failed = 0;
    for row in table
        .rows
        .iter()
        .filter(|r| r.d == "sqlite" && r.e == "none")
    {
        let r = crate::scenarios::run(&env, row).await;
        if !r.findings.fails.is_empty() {
            eprintln!("fault self-test: {} failed: {:?}", row.id, r.findings.fails);
            failed += 1;
        }
    }
    // Same seed and case index give the same schedule; the extra rows run.
    let (a, b) = (crate::extras::schedule(7, 3), crate::extras::schedule(7, 3));
    if a.parties != b.parties || a.jitter != b.jitter || !(2..=8).contains(&a.parties.len()) {
        eprintln!("fault self-test: random schedules are not deterministic");
        failed += 1;
    }
    let r = crate::extras::panic_in_tx_body(&env, Dialect::Sqlite).await;
    if !r.findings.fails.is_empty() {
        eprintln!(
            "fault self-test: panic_in_tx_body failed: {:?}",
            r.findings.fails
        );
        failed += 1;
    }
    let (r, _) = crate::extras::random_case(&env, &table.rows, Dialect::Sqlite, 7, 3).await;
    if !r.findings.fails.is_empty() {
        eprintln!(
            "fault self-test: random schedule failed: {:?}",
            r.findings.fails
        );
        failed += 1;
    }
    for c in table
        .cancels
        .iter()
        .filter(|c| c.d == "sqlite" && c.op == "single_write")
    {
        let r = crate::cancel::scenario(&env, c, "selftest_cancel", Dialect::Sqlite).await;
        if !r.findings.fails.is_empty() {
            eprintln!("fault self-test: {} failed: {:?}", c.id, r.findings.fails);
            failed += 1;
        }
    }
    std::fs::remove_dir_all(&env.dir).ok();
    i32::from(failed > 0)
}
