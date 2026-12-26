//! Rows beyond the matrix tables: a panic inside a transaction closure, seeded random
//! schedules over the `race.*` scenarios, and the RSS ceiling for streamed reads and bulk
//! writes.
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;

use loco_orm::error::Dialect;
use loco_orm::prelude::*;
use loco_orm::raw;

use crate::judge::{self, Findings};
use crate::races::{self, Kind};
use crate::rig::{self, Env};
use crate::rows::Row;
use crate::scenarios::{done, Result};

// ---------------------------------------------------------------- panic in a transaction

pub async fn panic_in_tx_body(env: &Env, d: Dialect) -> Result {
    let rig = rig::open(env, "panic_in_tx_body", d, |o| o).await;
    rig::warm_up(&rig.through).await;
    let db = rig.through.clone();
    let task = tokio::spawn(async move {
        db.transaction::<_, _, Error>(async move |tx| {
            raw::execute("INSERT INTO fx (id, n, tag) VALUES (9001, 1, 'p')")
                .run()
                .on(tx)
                .await?;
            if std::hint::black_box(true) {
                panic!("fault: panic in the transaction body");
            }
            Ok(())
        })
        .await
        .map(|_: ()| ())
    });
    let mut f = Findings::default();
    let seen = match tokio::time::timeout(env.bound, task).await {
        Err(_) => {
            f.fail("2: the caller did not return within the bound");
            "hang".to_owned()
        }
        Ok(Err(e)) if e.is_panic() => "panic propagated".to_owned(),
        Ok(Err(e)) => {
            f.fail(format!("1: task ended without the body's panic: {e}"));
            "cancelled".to_owned()
        }
        Ok(Ok(Ok(()))) => {
            f.fail("1: the panic was swallowed and the transaction committed");
            "committed".to_owned()
        }
        Ok(Ok(Err(e))) => {
            f.fail(format!(
                "1: the panic became an error ({}), it must propagate to the caller",
                e.label()
            ));
            format!("error {}", e.label())
        }
    };
    let left = raw::query::<(i64,)>("SELECT count(*) FROM fx WHERE id = 9001")
        .one()
        .on(&rig.direct)
        .await
        .map_or(-1, |r| r.0);
    if left != 0 {
        f.fail(format!(
            "5: {left} row(s) of the panicked transaction are visible"
        ));
    }
    judge::check_after(&mut f, &rig, &rig.through).await;
    rig.through.close().await;
    rig.direct.close().await;
    done(f, seen)
}

// ---------------------------------------------------------------- random schedules

pub fn splitmix(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

const KINDS: [(Kind, &str); 5] = [
    (Kind::Unique, "race.unique"),
    (Kind::Fk, "race.fk"),
    (Kind::Stale, "race.stale"),
    (Kind::Lost, "race.lost_update"),
    (Kind::Claim, "race.double_claim"),
];

/// A schedule: 2..=8 tasks, each of one of 1..=3 kinds; the transaction flag is per kind.
pub struct Schedule {
    pub parties: Vec<(Kind, bool)>,
    pub jitter: Vec<u64>,
    pub es: Vec<&'static str>,
}

pub fn schedule(seed: u64, index: usize) -> Schedule {
    let mut s = seed ^ (index as u64).wrapping_mul(0xD6E8_FEB8_6659_FD93);
    let n = 2 + (splitmix(&mut s) % 7) as usize;
    let nk = 1 + (splitmix(&mut s) % 3) as usize;
    let mut picked: Vec<(Kind, bool, &str)> = Vec::new();
    while picked.len() < nk {
        let (k, e) = KINDS[(splitmix(&mut s) % KINDS.len() as u64) as usize];
        if !picked.iter().any(|p| p.0 == k) {
            picked.push((k, splitmix(&mut s).is_multiple_of(2), e));
        }
    }
    let mut parties = Vec::new();
    let mut jitter = Vec::new();
    for i in 0..n {
        // The first tasks cover every picked kind, the rest are random.
        let p = if i < nk {
            &picked[i]
        } else {
            &picked[(splitmix(&mut s) % nk as u64) as usize]
        };
        parties.push((p.0, p.1));
        jitter.push(splitmix(&mut s) % 3000);
    }
    Schedule {
        parties,
        jitter,
        es: picked.iter().map(|p| p.2).collect(),
    }
}

pub async fn random_case(
    env: &Env,
    rows: &[Row],
    d: Dialect,
    seed: u64,
    index: usize,
) -> (Result, String) {
    let sch = schedule(seed, index);
    let desc = format!("{} task(s) over {}", sch.parties.len(), sch.es.join("+"));
    let rig = rig::open(env, &format!("rand{index}"), d, |o| o).await;
    let run = races::run_parties(&rig, &sch.parties, &sch.jitter).await;
    let mut f = Findings::default();
    for p in &run.panics {
        f.fail(format!("1: panic: {p}"));
    }
    if run.hang {
        f.fail("2: a task did not end within 40 s");
    }
    for v in &run.violations {
        f.fail(v.clone());
    }
    let dn = if d == Dialect::Postgres {
        "postgres"
    } else {
        "sqlite"
    };
    for e in &run.errors {
        // Allowed when any involved race row allows it.
        let mut first: Option<Findings> = None;
        let mut ok = false;
        for name in &sch.es {
            for row in rows.iter().filter(|r| r.e == *name && r.d == dn) {
                let mut t = Findings::default();
                judge::check_error(&mut t, row, e);
                if t.fails.is_empty() {
                    ok = true;
                } else if first.is_none() {
                    first = Some(t);
                }
            }
        }
        if !ok {
            match first {
                Some(t) => t.fails.into_iter().for_each(|m| f.fail(m)),
                None => f.fail(format!("3: unexpected {}", e.label())),
            }
        }
    }
    judge::check_after(&mut f, &rig, &rig.through).await;
    let observed = format!(
        "{desc}: ok={} err={} {}ms",
        run.oks,
        run.errors.len(),
        run.elapsed.as_millis()
    );
    rig.through.close().await;
    rig.direct.close().await;
    (done(f, observed.clone()), observed)
}

// ---------------------------------------------------------------- RSS ceiling

#[model(table_name = "fx_big")]
pub struct FxBig {
    pub id: Id<FxBig>,
    pub pad: String,
}

fn rss_kib() -> u64 {
    std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|s| {
            s.lines()
                .find_map(|l| l.strip_prefix("VmRSS:"))
                .and_then(|v| v.split_whitespace().next().map(str::to_owned))
        })
        .and_then(|v| v.parse().ok())
        .unwrap_or(0)
}

/// Samples the resident set every few milliseconds until dropped.
struct Peak {
    max: Arc<AtomicU64>,
    stop: Arc<std::sync::atomic::AtomicBool>,
}

impl Peak {
    fn start() -> Peak {
        let max = Arc::new(AtomicU64::new(rss_kib()));
        let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let (m, s) = (max.clone(), stop.clone());
        std::thread::spawn(move || {
            while !s.load(Ordering::Relaxed) {
                m.fetch_max(rss_kib(), Ordering::Relaxed);
                std::thread::sleep(Duration::from_millis(4));
            }
        });
        Peak { max, stop }
    }
    fn mib(&self) -> f64 {
        self.max.load(Ordering::Relaxed) as f64 / 1024.0
    }
}

impl Drop for Peak {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

const PAD: usize = 1000;
const READ_ROWS: i64 = 600_000; // ~600 MB of payload: more than twice the ceiling

pub async fn rss_streamed_read(env: &Env, d: Dialect, ceiling_mib: f64) -> Result {
    let rig = rig::open(env, "rss_read", d, |o| o).await;
    raw::execute("DROP TABLE IF EXISTS fx_big")
        .run()
        .on(&rig.direct)
        .await
        .unwrap();
    raw::execute("CREATE TABLE fx_big (id bigint PRIMARY KEY, pad text NOT NULL)")
        .run()
        .on(&rig.direct)
        .await
        .unwrap();
    let fill = if d == Dialect::Postgres {
        format!("INSERT INTO fx_big SELECT g, repeat(md5(g::text), {}) FROM generate_series(1, {READ_ROWS}) g", PAD / 32)
    } else {
        format!("WITH RECURSIVE s(g) AS (SELECT 1 UNION ALL SELECT g + 1 FROM s WHERE g < {READ_ROWS}) INSERT INTO fx_big SELECT g, substr(hex(randomblob({})), 1, {PAD}) FROM s", PAD / 2)
    };
    raw::execute(&fill).run().on(&rig.direct).await.unwrap();
    rig::warm_up(&rig.through).await;
    let base = rss_kib() as f64 / 1024.0;
    let peak = Peak::start();
    let mut f = Findings::default();
    let mut seen = 0u64;
    let mut bytes = 0u64;
    let r = async {
        let mut rows = FxBig::query().stream().on(&rig.through).await?;
        while let Some(m) = rows.next().await? {
            seen += 1;
            bytes += m.pad.len() as u64;
        }
        Ok::<_, Error>(())
    }
    .await;
    if let Err(e) = r {
        f.fail(format!("3: the stream failed with {} ({e})", e.label()));
    }
    if seen != READ_ROWS as u64 {
        f.fail(format!("5: read {seen} of {READ_ROWS} rows"));
    }
    let top = peak.mib();
    drop(peak);
    if top > ceiling_mib {
        f.fail(format!(
            "rss: peak {top:.0} MiB over the {ceiling_mib:.0} MiB ceiling while streaming {} MiB",
            bytes / (1 << 20)
        ));
    }
    raw::execute("DROP TABLE fx_big")
        .run()
        .on(&rig.direct)
        .await
        .ok();
    rig.through.close().await;
    rig.direct.close().await;
    done(
        f,
        format!(
            "streamed {seen} rows ({} MiB), peak RSS {top:.0} MiB (start {base:.0})",
            bytes / (1 << 20)
        ),
    )
}

const WRITE_ROWS: i64 = 500_000;
const CHUNK: i64 = 5_000;

pub async fn rss_bulk_write(env: &Env, d: Dialect, ceiling_mib: f64) -> Result {
    let rig = rig::open(env, "rss_write", d, |o| o).await;
    raw::execute("DROP TABLE IF EXISTS fx_big")
        .run()
        .on(&rig.direct)
        .await
        .unwrap();
    raw::execute("CREATE TABLE fx_big (id bigint PRIMARY KEY, pad text NOT NULL)")
        .run()
        .on(&rig.direct)
        .await
        .unwrap();
    rig::warm_up(&rig.through).await;
    let base = rss_kib() as f64 / 1024.0;
    let peak = Peak::start();
    let pad = "x".repeat(PAD);
    let mut f = Findings::default();
    let mut wrote = 0u64;
    let db = rig.through.clone();
    let r = db
        .transaction::<_, _, Error>(async |tx| {
            let mut at = 0;
            let mut total = 0u64;
            while at < WRITE_ROWS {
                let rows = (at..at + CHUNK).map(|i| {
                    FxBig::new()
                        .set(FxBig::id, Id::new(i + 1))
                        .set(FxBig::pad, pad.clone())
                });
                total += FxBig::insert_all(rows).run().on(tx).await?;
                at += CHUNK;
            }
            Ok(total)
        })
        .await;
    match r {
        Ok(n) => wrote = n,
        Err(e) => f.fail(format!("3: the bulk write failed with {} ({e})", e.label())),
    }
    let have = raw::query::<(i64,)>("SELECT count(*) FROM fx_big")
        .one()
        .on(&rig.direct)
        .await
        .map_or(-1, |r| r.0);
    if have != WRITE_ROWS {
        f.fail(format!("5: {have} of {WRITE_ROWS} rows are stored"));
    }
    let top = peak.mib();
    drop(peak);
    if top > ceiling_mib {
        f.fail(format!(
            "rss: peak {top:.0} MiB over the {ceiling_mib:.0} MiB ceiling while writing {WRITE_ROWS} rows in chunks of {CHUNK}"
        ));
    }
    raw::execute("DROP TABLE fx_big")
        .run()
        .on(&rig.direct)
        .await
        .ok();
    rig.through.close().await;
    rig.direct.close().await;
    done(
        f,
        format!("wrote {wrote} rows, peak RSS {top:.0} MiB (start {base:.0})"),
    )
}
