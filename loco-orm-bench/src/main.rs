//! loco-orm-bench (D136): five operations on loco-orm, raw sqlx, Sea-ORM and Diesel.
//!
//!   loco-orm-bench --out bench.json [--only loco-orm,sqlx] [--keep-db DIR]
//!
//! SQLite always; PostgreSQL too when `ORM_PG_URL` is set (it recreates `bench_users` and
//! `bench_posts` in that database). Build with `--release`. Each contender gets a freshly created
//! and seeded database. Results are the median of 5 runs, in microseconds per operation.

#[cfg(feature = "alloc-count")]
mod alloc;
mod common;
mod diesel_bench;
mod loco;
mod raw_sqlx;
mod seaorm;

use std::collections::BTreeMap;
use std::process::ExitCode;

use common::{Backend, Op, Target, OPS};
use serde_json::{json, Value};

#[cfg(feature = "alloc-count")]
#[global_allocator]
static COUNTING: alloc::Counting = alloc::Counting;

const CONTENDERS: [&str; 4] = ["loco-orm", "sqlx", "sea-orm", "diesel"];

enum Contender {
    Loco(loco::Bench),
    Sqlx(raw_sqlx::Bench),
    Sea(seaorm::Bench),
    Diesel(diesel_bench::Bench),
}

impl Contender {
    async fn connect(name: &str, t: &Target) -> Result<Self, String> {
        common::verify_seed(t).await?;
        Ok(match name {
            "loco-orm" => Contender::Loco(loco::Bench::connect(t).await?),
            "sqlx" => Contender::Sqlx(raw_sqlx::Bench::connect(t).await?),
            "sea-orm" => Contender::Sea(seaorm::Bench::connect(t).await?),
            "diesel" => Contender::Diesel(diesel_bench::Bench::connect(t).await?),
            other => return Err(format!("unknown contender {other}")),
        })
    }

    async fn pass(&mut self, op: usize, iters: usize) -> Result<f64, String> {
        match self {
            Contender::Loco(b) => b.pass(op, iters).await,
            Contender::Sqlx(b) => b.pass(op, iters).await,
            Contender::Sea(b) => b.pass(op, iters).await,
            Contender::Diesel(b) => b.pass(op, iters).await,
        }
    }
}

/// Measure every contender on one backend. Passes are interleaved: for each operation, a warm-up
/// pass per contender, then `RUNS` rounds in which each contender runs one pass (the starting
/// contender rotates), so load on the machine lands on all of them alike.
async fn measure(
    backend: Backend,
    names: &[&'static str],
    mut contenders: Vec<Contender>,
    results: &mut BTreeMap<(Backend, &'static str), Vec<Op>>,
) -> Result<(), String> {
    let n = contenders.len();
    let mut samples: Vec<Vec<Vec<f64>>> = vec![vec![Vec::new(); OPS.len()]; n];
    for (k, (_, label, iters)) in OPS.iter().enumerate() {
        eprintln!("  {} {label}", backend.name());
        for c in &mut contenders {
            c.pass(k, (iters / 10).max(1)).await?;
        }
        for run in 0..common::RUNS {
            for j in 0..n {
                let c = (j + run) % n;
                samples[c][k].push(contenders[c].pass(k, *iters).await?);
            }
        }
    }
    for (c, per_op) in samples.into_iter().enumerate() {
        results.insert(
            (backend, names[c]),
            per_op.into_iter().map(common::op).collect(),
        );
    }
    Ok(())
}

fn table(
    results: &BTreeMap<(Backend, &'static str), Vec<Op>>,
    backend: Backend,
    order: &[&'static str],
) -> String {
    let cols: Vec<&&str> = order
        .iter()
        .filter(|c| results.contains_key(&(backend, **c)))
        .collect();
    let mut out = format!(
        "\n{} (median of {} runs, microseconds per op; ratio = contender / sqlx)\n\n",
        backend.name(),
        common::RUNS
    );
    out += &format!("{:<32}", "operation");
    for c in &cols {
        out += &format!("{c:>20}");
    }
    out += "\n";
    out += &"-".repeat(32 + 20 * cols.len());
    out += "\n";
    for (k, (_, label, _)) in OPS.iter().enumerate() {
        out += &format!("{label:<32}");
        for c in &cols {
            let v = results[&(backend, **c)][k].median;
            let cell = match results.get(&(backend, "sqlx")) {
                Some(base) if **c != "sqlx" => format!("{v:.1} ({:.2}x)", v / base[k].median),
                _ => format!("{v:.1}"),
            };
            out += &format!("{cell:>20}");
        }
        out += "\n";
    }
    out
}

/// The 1-minute load average and CPU count: on a shared machine the figures below are only as good
/// as the machine was idle, so the report carries both.
fn load() -> Value {
    let avg = std::fs::read_to_string("/proc/loadavg").ok().and_then(|t| {
        t.split_whitespace()
            .next()
            .and_then(|v| v.parse::<f64>().ok())
    });
    json!({ "load_average_1m": avg, "cpus": std::thread::available_parallelism().map(|n| n.get()).ok() })
}

fn arg(name: &str) -> Option<String> {
    let args: Vec<String> = std::env::args().collect();
    args.iter()
        .position(|a| a == name)
        .and_then(|i| args.get(i + 1))
        .cloned()
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> ExitCode {
    #[cfg(feature = "alloc-count")]
    if std::env::args().any(|a| a == "--allocs") {
        return allocs().await;
    }
    // `--sql`: print the SQL loco-orm and raw sqlx send for every operation, then exit.
    if std::env::args().any(|a| a == "--sql") {
        let dir = std::env::temp_dir().join(format!("loco-orm-sql-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let mut targets = vec![common::prepare_sqlite(&dir, "sql").await.expect("sqlite")];
        if let Some(url) = std::env::var("ORM_PG_URL").ok().filter(|s| !s.is_empty()) {
            targets.push(common::prepare_postgres(&url).await.expect("pg"));
        }
        for t in targets {
            let mut b = loco::Bench::connect(&t).await.expect("connect");
            println!("== {}", t.backend.name());
            for (k, (_, label, _)) in OPS.iter().enumerate() {
                println!("-- {label}\n loco-orm:");
                for l in b.sql_of(k).await.expect("sql_of") {
                    println!("    {l}");
                }
                println!(" sqlx:");
                for l in raw_sqlx::sql_of(t.backend, k) {
                    println!("    {l}");
                }
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
        return ExitCode::SUCCESS;
    }
    // `--profile CONTENDER:OP_INDEX:ITERS` (sqlite, or postgres with `--pg`): one contender, one op, one
    // pass, for callgrind/perf. No JSON.
    if let Some(spec) = arg("--profile") {
        let p: Vec<&str> = spec.split(':').collect();
        let (name, op, iters) = (
            p[0],
            p[1].parse::<usize>().unwrap_or(0),
            p[2].parse::<usize>().unwrap_or(1000),
        );
        let dir = std::env::temp_dir().join(format!("loco-orm-prof-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let target = if std::env::args().any(|a| a == "--pg") {
            common::prepare_postgres(&std::env::var("ORM_PG_URL").unwrap_or_default()).await
        } else {
            common::prepare_sqlite(&dir, name).await
        };
        let target = target.expect("prepare");
        let mut c = Contender::connect(name, &target).await.expect("connect");
        c.pass(op, 50).await.expect("warm");
        let us = c.pass(op, iters).await.expect("pass");
        eprintln!("{name} op {op}: {us:.1} us/op");
        let _ = std::fs::remove_dir_all(&dir);
        return ExitCode::SUCCESS;
    }
    let Some(out_path) = arg("--out") else {
        eprintln!("usage: loco-orm-bench --out bench.json [--only loco-orm,sqlx,sea-orm,diesel] [--keep-db DIR]");
        return ExitCode::from(2);
    };
    let only: Option<Vec<String>> =
        arg("--only").map(|s| s.split(',').map(str::to_owned).collect());
    let keep = arg("--keep-db");
    let dir = keep.clone().map_or_else(
        || std::env::temp_dir().join(format!("loco-orm-bench-{}", std::process::id())),
        Into::into,
    );
    if let Err(e) = std::fs::create_dir_all(&dir) {
        eprintln!("cannot create {}: {e}", dir.display());
        return ExitCode::FAILURE;
    }

    let load_before = load();
    let mut backends = vec![Backend::Sqlite];
    let pg_url = std::env::var("ORM_PG_URL").ok().filter(|s| !s.is_empty());
    if pg_url.is_some() {
        backends.push(Backend::Postgres);
    }

    let mut results: BTreeMap<(Backend, &'static str), Vec<Op>> = BTreeMap::new();
    let mut skipped: BTreeMap<String, String> = BTreeMap::new();
    if pg_url.is_none() {
        skipped.insert("postgres".into(), "ORM_PG_URL is not set".into());
    }
    let mut failed = false;
    for backend in backends {
        let mut names = Vec::new();
        let mut contenders = Vec::new();
        for contender in CONTENDERS {
            if only
                .as_ref()
                .is_some_and(|o| !o.iter().any(|c| c == contender))
            {
                continue;
            }
            // SQLite: a fresh file per contender. PostgreSQL: one set of tables for all (the
            // contenders run one after another inside a single task, never concurrently).
            let prepared = match backend {
                Backend::Sqlite => common::prepare_sqlite(&dir, contender).await,
                Backend::Postgres if contenders.is_empty() => {
                    common::prepare_postgres(pg_url.as_deref().unwrap_or_default()).await
                }
                Backend::Postgres => Ok(Target {
                    backend,
                    url: pg_url.clone().unwrap_or_default(),
                    path: None,
                }),
            };
            let target = match prepared {
                Ok(t) => t,
                Err(e) => {
                    eprintln!("{}/{contender}: prepare failed: {e}", backend.name());
                    failed = true;
                    continue;
                }
            };
            match Contender::connect(contender, &target).await {
                Ok(c) => {
                    names.push(contender);
                    contenders.push(c);
                }
                Err(e) if e.starts_with("skipped:") => {
                    eprintln!("  {contender}/{}: {e}", backend.name());
                    skipped.insert(format!("{contender}/{}", backend.name()), e);
                }
                Err(e) => {
                    eprintln!("{}/{contender} FAILED: {e}", backend.name());
                    failed = true;
                }
            }
        }
        eprintln!("running {} ({})", backend.name(), names.join(", "));
        if let Err(e) = measure(backend, &names, contenders, &mut results).await {
            eprintln!("{} FAILED: {e}", backend.name());
            failed = true;
        }
    }
    if keep.is_none() {
        let _ = std::fs::remove_dir_all(&dir);
    }

    let mut by_backend = serde_json::Map::new();
    for ((backend, contender), ops) in &results {
        let entry = by_backend
            .entry(backend.name())
            .or_insert_with(|| json!({ "medians": {}, "samples": {}, "ratio_to_sqlx": {} }));
        let medians: Value = OPS
            .iter()
            .zip(ops)
            .map(|((k, ..), o)| ((*k).to_owned(), json!(o.median)))
            .collect::<serde_json::Map<_, _>>()
            .into();
        let samples: Value = OPS
            .iter()
            .zip(ops)
            .map(|((k, ..), o)| ((*k).to_owned(), json!(o.samples)))
            .collect::<serde_json::Map<_, _>>()
            .into();
        entry["medians"][*contender] = medians;
        entry["samples"][*contender] = samples;
        if let Some(base) = results.get(&(*backend, "sqlx")) {
            let ratios: Value = OPS
                .iter()
                .enumerate()
                .map(|(k, (key, ..))| ((*key).to_owned(), json!(ops[k].median / base[k].median)))
                .collect::<serde_json::Map<_, _>>()
                .into();
            entry["ratio_to_sqlx"][*contender] = ratios;
        }
    }
    let report = json!({
        "unit": format!("microseconds per op, median of {} runs", common::RUNS),
        "operations": OPS.iter().map(|(k, label, iters)| json!({ "key": k, "label": label, "iterations": iters })).collect::<Vec<_>>(),
        "seed": { "users": common::USERS, "posts_per_user": common::POSTS_PER_USER },
        "sqlite": "fresh file per contender; sqlx contender: sqlx defaults (journal_mode as created, synchronous=FULL); loco-orm: its D145 file-database defaults (WAL, synchronous=NORMAL)",
        "results": Value::Object(by_backend),
        "skipped": skipped,
        "debug_build": cfg!(debug_assertions),
        "machine": { "before": load_before, "after": load() },
    });
    if let Err(e) = std::fs::write(
        &out_path,
        serde_json::to_string_pretty(&report).unwrap_or_default() + "\n",
    ) {
        eprintln!("cannot write {out_path}: {e}");
        return ExitCode::FAILURE;
    }
    if cfg!(debug_assertions) {
        eprintln!("WARNING: debug build; numbers are meaningless. Use --release.");
    }
    for backend in [Backend::Sqlite, Backend::Postgres] {
        if results.keys().any(|(b, _)| *b == backend) {
            print!("{}", table(&results, backend, &CONTENDERS));
        }
    }
    for (k, v) in &skipped {
        println!("\nskipped {k}: {v}");
    }
    if failed {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}

/// `--allocs`: allocations per operation and per rendered statement, loco-orm only. Needs the
/// `alloc-count` feature.
#[cfg(feature = "alloc-count")]
async fn allocs() -> ExitCode {
    let dir = std::env::temp_dir().join(format!("loco-orm-allocs-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    let mut targets = vec![common::prepare_sqlite(&dir, "loco-orm").await];
    if let Some(url) = std::env::var("ORM_PG_URL").ok().filter(|s| !s.is_empty()) {
        targets.push(common::prepare_postgres(&url).await);
    }
    for target in targets {
        let target = match target {
            Ok(t) => t,
            Err(e) => {
                eprintln!("prepare failed: {e}");
                return ExitCode::FAILURE;
            }
        };
        let mut bench = match loco::Bench::connect(&target).await {
            Ok(b) => b,
            Err(e) => {
                eprintln!("connect failed: {e}");
                return ExitCode::FAILURE;
            }
        };
        println!(
            "\n{} (allocations and bytes per call)\n",
            target.backend.name()
        );
        for (label, (a, b)) in bench.render_allocs(target.backend) {
            println!("{label:<40}{a:>10.1} allocs{b:>12.0} bytes");
        }
        for (k, (_, label, iters)) in OPS.iter().enumerate() {
            let n = (iters / 10).clamp(20, 500);
            // Warm up (connections, prepared statements, the shape cache), then count.
            if let Err(e) = bench.pass(k, n).await {
                eprintln!("{label}: {e}");
                return ExitCode::FAILURE;
            }
            let (a0, b0) = alloc::now();
            if let Err(e) = bench.pass(k, n).await {
                eprintln!("{label}: {e}");
                return ExitCode::FAILURE;
            }
            let (a1, b1) = alloc::now();
            println!(
                "{label:<40}{:>10.1} allocs{:>12.0} bytes",
                (a1 - a0) as f64 / n as f64,
                (b1 - b0) as f64 / n as f64
            );
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
    ExitCode::SUCCESS
}
