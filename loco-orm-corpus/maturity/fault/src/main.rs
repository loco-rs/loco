//! `fault`: runs maturity/faults.toml through the fault proxy and applies the pass criteria
//! of PLAN 5A.5. The contract (CLI, outputs, exit codes) is maturity/INSTRUMENTS.md.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "a command-line test tool stops at the first error"
)]

mod cancel;
mod extras;
mod fixture;
mod judge;
mod migrations;
mod ops;
mod output;
mod proxy;
mod races;
mod rig;
mod rows;
mod scenarios;
mod scenarios2;
mod scenarios3;

use std::path::PathBuf;
use std::time::{Duration, Instant};

use loco_orm::error::Dialect;
use loco_orm::prelude::*;
use loco_orm::{raw, ConnectOptions};

use crate::output::{Case, Out};

const VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Default)]
struct Args {
    round: i64,
    dialect: String,
    seed: String,
    out: Option<PathBuf>,
    round_toml: Option<PathBuf>,
    pg_url: Option<String>,
    budget: Option<f64>,
    replay: Option<PathBuf>,
    self_test: bool,
    filter: String,
}

fn usage(msg: &str) -> ! {
    eprintln!("fault: {msg}");
    eprintln!(
        "usage: run --round N --dialect sqlite|postgres --seed HEX16 --out DIR --round-toml PATH \
         [--pg-url URL] [--budget-seconds S] [--calibrate] | --replay FILE --dialect D [--pg-url U] | --self-test"
    );
    std::process::exit(2)
}

fn parse() -> Args {
    let mut a = Args {
        dialect: "sqlite".into(),
        seed: "0000000000000000".into(),
        ..Args::default()
    };
    let mut it = std::env::args().skip(1);
    while let Some(k) = it.next() {
        let mut val = || {
            it.next()
                .unwrap_or_else(|| usage(&format!("{k} needs a value")))
        };
        match k.as_str() {
            "--round" => {
                a.round = val()
                    .parse()
                    .unwrap_or_else(|_| usage("--round is not an integer"))
            }
            "--dialect" => a.dialect = val(),
            "--seed" => a.seed = val(),
            "--out" => a.out = Some(val().into()),
            "--round-toml" => a.round_toml = Some(val().into()),
            "--pg-url" => a.pg_url = Some(val()),
            "--budget-seconds" => {
                a.budget = Some(val().parse().unwrap_or_else(|_| usage("--budget-seconds")))
            }
            "--replay" => a.replay = Some(val().into()),
            "--filter" => a.filter = val(),
            "--calibrate" => {}
            "--self-test" => a.self_test = true,
            other => usage(&format!("unknown argument {other}")),
        }
    }
    if !matches!(a.dialect.as_str(), "sqlite" | "postgres") {
        usage("--dialect must be sqlite or postgres");
    }
    a
}

/// `postgres://u:p@h/db?x` with another database name.
fn with_database(url: &str, db: &str) -> String {
    let (head, query) = url.split_once('?').map_or((url, ""), |(h, q)| (h, q));
    let auth_end = head.find("://").map_or(0, |i| i + 3);
    let base = match head[auth_end..].find('/') {
        Some(i) => &head[..auth_end + i],
        None => head,
    };
    if query.is_empty() {
        format!("{base}/{db}")
    } else {
        format!("{base}/{db}?{query}")
    }
}

/// The scratch database of this run on PostgreSQL; dropped by `finish`.
struct Scratch {
    admin: Db,
    name: String,
    url: String,
}

impl Scratch {
    async fn create(admin_url: &str) -> Scratch {
        let admin = Db::connect_with(ConnectOptions::new(admin_url).max_connections(1))
            .await
            .unwrap_or_else(|e| {
                eprintln!("fault: cannot connect to --pg-url: {e}");
                std::process::exit(2)
            });
        let name = format!("mi_fault_{}_0", std::process::id());
        raw::execute(&format!("DROP DATABASE IF EXISTS {name}"))
            .run()
            .on(&admin)
            .await
            .ok();
        if let Err(e) = raw::execute(&format!("CREATE DATABASE {name}"))
            .run()
            .on(&admin)
            .await
        {
            eprintln!("fault: cannot create {name}: {e}");
            std::process::exit(2);
        }
        Scratch {
            url: with_database(admin_url, &name),
            admin,
            name,
        }
    }

    async fn finish(self) {
        raw::execute(&format!(
            "DROP DATABASE IF EXISTS {} WITH (FORCE)",
            self.name
        ))
        .run()
        .on(&self.admin)
        .await
        .ok();
    }
}

fn round_volume(path: &PathBuf) -> (serde_json::Value, serde_json::Value) {
    let text = std::fs::read_to_string(path).unwrap_or_else(|e| {
        eprintln!("fault: {}: {e}", path.display());
        std::process::exit(2)
    });
    let v: toml::Value = toml::from_str(&text).unwrap_or_else(|e| {
        eprintln!("fault: {}: {e}", path.display());
        std::process::exit(2)
    });
    let fault = v.get("fault").cloned().unwrap_or_else(|| {
        eprintln!("fault: {} has no [fault] section", path.display());
        std::process::exit(2)
    });
    let json = serde_json::to_value(&fault).unwrap();
    (json.clone(), json)
}

fn dialect_of(s: &str) -> Dialect {
    if s == "postgres" {
        Dialect::Postgres
    } else {
        Dialect::Sqlite
    }
}

#[tokio::main(flavor = "multi_thread", worker_threads = 4)]
async fn main() {
    let a = parse();
    if a.self_test {
        std::process::exit(output::self_test().await);
    }
    if let Some(case_file) = &a.replay {
        std::process::exit(replay(&a, case_file).await);
    }
    let (Some(out_dir), Some(round_toml)) = (a.out.clone(), a.round_toml.clone()) else {
        usage("--out and --round-toml are required")
    };
    let (volume, fault) = round_volume(&round_toml);
    let matrix = fault
        .get("matrix")
        .and_then(|m| m.as_str())
        .unwrap_or("faults.toml");
    let repeats = fault
        .get("repeats_per_row")
        .and_then(|m| m.as_u64())
        .unwrap_or(1)
        .max(1) as usize;
    let matrix_path = round_toml
        .parent()
        .map_or(PathBuf::from(matrix), |p| p.join(matrix));
    let table = rows::load(matrix_path.to_str().unwrap());
    std::fs::create_dir_all(out_dir.join("cases")).unwrap_or_else(|e| {
        eprintln!("fault: {}: {e}", out_dir.display());
        std::process::exit(2)
    });
    let scratch_dir = std::env::temp_dir().join(format!("mi_fault_{}", std::process::id()));
    std::fs::create_dir_all(&scratch_dir).unwrap();
    let scratch = if a.dialect == "postgres" {
        let Some(url) = &a.pg_url else {
            usage("--pg-url is required for --dialect postgres")
        };
        Some(Scratch::create(url).await)
    } else {
        None
    };
    let env = rig::Env {
        pg_url: scratch.as_ref().map(|s| s.url.clone()),
        dir: scratch_dir.clone(),
        bound: Duration::from_secs(table.bound_seconds),
        seq: Default::default(),
    };

    let started = Instant::now();
    let mut out = Out::new(&a.dialect, a.round, &a.seed, out_dir.clone());
    out.matrix = matrix_path.to_string_lossy().into_owned();
    let mut index = 0usize;
    let mut truncated = false;
    let dl = dialect_of(&a.dialect);
    let ceiling = fault
        .get("rss_ceiling_mib")
        .and_then(|v| v.as_f64())
        .unwrap_or(256.0);
    let schedules = fault
        .get("random_schedules_per_dialect")
        .and_then(|v| v.as_i64())
        .unwrap_or(0)
        .max(0) as usize;
    let seed_n = u64::from_str_radix(&a.seed, 16).unwrap_or(0);
    let over = |started: &Instant| {
        a.budget
            .is_some_and(|b| started.elapsed().as_secs_f64() >= b)
    };
    let push = |out: &mut Out,
                index: &mut usize,
                id: &str,
                e: Option<String>,
                repeat: usize,
                r: scenarios::Result| {
        *index += 1;
        eprintln!(
            "{} {id} r{repeat} -> {}",
            if r.findings.fails.is_empty() {
                "PASS"
            } else {
                "FAIL"
            },
            r.observed
        );
        out.case(Case {
            id: id.to_owned(),
            e,
            cancel: false,
            index: *index,
            repeat,
            fails: r.findings.fails.clone(),
            notes: r.findings.notes.clone(),
            observed: r.observed.clone(),
        });
    };
    // Resident set first, while the process is still small.
    if "FLT.X.rss".contains(&a.filter) || a.filter.contains("rss") {
        let dn = &a.dialect;
        for (name, streamed) in [("streamed_read", true), ("bulk_write", false)] {
            if over(&started) {
                truncated = true;
                break;
            }
            let r = if streamed {
                extras::rss_streamed_read(&env, dl, ceiling).await
            } else {
                extras::rss_bulk_write(&env, dl, ceiling).await
            };
            push(
                &mut out,
                &mut index,
                &format!("FLT.X.rss.{name}.{dn}"),
                None,
                0,
                r,
            );
        }
    }
    'rows: for row in table
        .rows
        .iter()
        .filter(|r| r.d == a.dialect && r.id.contains(&a.filter))
    {
        for repeat in 0..repeats {
            if a.budget
                .is_some_and(|b| started.elapsed().as_secs_f64() >= b)
            {
                truncated = true;
                break 'rows;
            }
            let r = scenarios::run(&env, row).await;
            if r.todo {
                eprintln!("fault: {} is not implemented yet", row.id);
                break;
            }
            index += 1;
            eprintln!(
                "{} {} r{repeat} -> {}",
                if r.findings.fails.is_empty() {
                    "PASS"
                } else {
                    "FAIL"
                },
                row.id,
                r.observed
            );
            out.case(Case {
                id: row.id.clone(),
                e: Some(row.e.clone()),
                cancel: false,
                index,
                repeat,
                fails: r.findings.fails.clone(),
                notes: r.findings.notes.clone(),
                observed: r.observed.clone(),
            });
        }
    }
    'cancels: for row in table
        .cancels
        .iter()
        .filter(|r| r.d == a.dialect && r.id.contains(&a.filter))
    {
        for repeat in 0..repeats {
            if a.budget
                .is_some_and(|b| started.elapsed().as_secs_f64() >= b)
            {
                truncated = true;
                break 'cancels;
            }
            let r =
                cancel::scenario(&env, row, &row.id.replace('.', "_"), dialect_of(&row.d)).await;
            if r.todo {
                eprintln!("fault: {} is not implemented yet", row.id);
                break;
            }
            index += 1;
            eprintln!(
                "{} {} r{repeat} -> {}",
                if r.findings.fails.is_empty() {
                    "PASS"
                } else {
                    "FAIL"
                },
                row.id,
                r.observed
            );
            out.case(Case {
                id: row.id.clone(),
                e: None,
                cancel: true,
                index,
                repeat,
                fails: r.findings.fails.clone(),
                notes: r.findings.notes.clone(),
                observed: r.observed.clone(),
            });
        }
    }
    if "FLT.X.panic_in_tx_body".contains(&a.filter) {
        for e in table.extras.iter().filter(|x| x.d.contains(&a.dialect)) {
            if e.id != "FLT.X.panic_in_tx_body" {
                eprintln!("fault: {} is not implemented yet", e.id);
                continue;
            }
            for repeat in 0..repeats {
                if over(&started) {
                    truncated = true;
                    break;
                }
                let r = extras::panic_in_tx_body(&env, dl).await;
                push(&mut out, &mut index, &e.id, None, repeat, r);
            }
        }
    }
    if "FLT.X.random_schedule".contains(&a.filter) {
        for i in 0..schedules {
            if over(&started) {
                truncated = true;
                break;
            }
            let (r, _) = extras::random_case(&env, &table.rows, dl, seed_n, i).await;
            let id = format!("FLT.X.random_schedule.{}", a.dialect);
            push(&mut out, &mut index, &id, None, i, r);
        }
    }
    let seconds = started.elapsed().as_secs_f64();
    let failed = out.write(VERSION, volume, seconds, truncated);
    if let Some(s) = scratch {
        s.finish().await;
    }
    std::fs::remove_dir_all(scratch_dir).ok();
    std::process::exit(i32::from(failed > 0 || truncated));
}

/// `run --replay FILE`: exits 1 while the recorded defect is present, 0 once it is fixed.
async fn replay(a: &Args, file: &PathBuf) -> i32 {
    let text = std::fs::read_to_string(file).unwrap_or_else(|e| {
        eprintln!("fault: {}: {e}", file.display());
        std::process::exit(2)
    });
    let case: serde_json::Value = serde_json::from_str(&text).unwrap_or_else(|e| {
        eprintln!("fault: {}: {e}", file.display());
        std::process::exit(2)
    });
    let id = case["row"].as_str().unwrap_or_default().to_owned();
    let matrix = case["matrix"]
        .as_str()
        .unwrap_or("loco-orm-corpus/maturity/faults.toml");
    let table = rows::load(matrix);
    if id.starts_with("FLT.X.") {
        let d = dialect_of(&a.dialect);
        let scratch_dir = std::env::temp_dir().join(format!("mi_fault_{}", std::process::id()));
        std::fs::create_dir_all(&scratch_dir).unwrap();
        let scratch = match (d, &a.pg_url) {
            (Dialect::Postgres, Some(u)) => Some(Scratch::create(u).await),
            (Dialect::Postgres, None) => usage("--pg-url is required for --dialect postgres"),
            _ => None,
        };
        let env = rig::Env {
            pg_url: scratch.as_ref().map(|s| s.url.clone()),
            dir: scratch_dir.clone(),
            bound: Duration::from_secs(table.bound_seconds),
            seq: Default::default(),
        };
        let r = if id == "FLT.X.panic_in_tx_body" {
            extras::panic_in_tx_body(&env, d).await
        } else if id.starts_with("FLT.X.random_schedule") {
            let seed = u64::from_str_radix(case["seed"].as_str().unwrap_or("0"), 16).unwrap_or(0);
            let at = case["repeat"].as_u64().unwrap_or(0) as usize;
            extras::random_case(&env, &table.rows, d, seed, at).await.0
        } else if id.starts_with("FLT.X.rss.streamed_read") {
            extras::rss_streamed_read(&env, d, 256.0).await
        } else if id.starts_with("FLT.X.rss.bulk_write") {
            extras::rss_bulk_write(&env, d, 256.0).await
        } else {
            eprintln!("fault: row {id} is not known");
            return 2;
        };
        for m in &r.findings.fails {
            println!("{m}");
        }
        if let Some(s) = scratch {
            s.finish().await;
        }
        std::fs::remove_dir_all(scratch_dir).ok();
        return i32::from(!r.findings.fails.is_empty());
    }
    if let Some(c) = table.cancels.iter().find(|r| r.id == id) {
        let d = dialect_of(&a.dialect);
        let scratch_dir = std::env::temp_dir().join(format!("mi_fault_{}", std::process::id()));
        std::fs::create_dir_all(&scratch_dir).unwrap();
        let scratch = match (d, &a.pg_url) {
            (Dialect::Postgres, Some(u)) => Some(Scratch::create(u).await),
            (Dialect::Postgres, None) => usage("--pg-url is required for --dialect postgres"),
            _ => None,
        };
        let env = rig::Env {
            pg_url: scratch.as_ref().map(|s| s.url.clone()),
            dir: scratch_dir.clone(),
            bound: Duration::from_secs(table.bound_seconds),
            seq: Default::default(),
        };
        let r = cancel::scenario(&env, c, &c.id.replace('.', "_"), d).await;
        for m in &r.findings.fails {
            println!("{m}");
        }
        if let Some(s) = scratch {
            s.finish().await;
        }
        std::fs::remove_dir_all(scratch_dir).ok();
        return i32::from(!r.findings.fails.is_empty());
    }
    let Some(row) = table.rows.iter().find(|r| r.id == id) else {
        eprintln!("fault: row {id} is not in {matrix}");
        return 2;
    };
    let d = dialect_of(&a.dialect);
    let scratch_dir = std::env::temp_dir().join(format!("mi_fault_{}", std::process::id()));
    std::fs::create_dir_all(&scratch_dir).unwrap();
    let scratch = match (d, &a.pg_url) {
        (Dialect::Postgres, Some(u)) => Some(Scratch::create(u).await),
        (Dialect::Postgres, None) => usage("--pg-url is required for --dialect postgres"),
        _ => None,
    };
    let env = rig::Env {
        pg_url: scratch.as_ref().map(|s| s.url.clone()),
        dir: scratch_dir.clone(),
        bound: Duration::from_secs(table.bound_seconds),
        seq: Default::default(),
    };
    let r = scenarios::run(&env, row).await;
    for m in &r.findings.fails {
        println!("{m}");
    }
    if let Some(s) = scratch {
        s.finish().await;
    }
    std::fs::remove_dir_all(scratch_dir).ok();
    i32::from(!r.findings.fails.is_empty())
}
