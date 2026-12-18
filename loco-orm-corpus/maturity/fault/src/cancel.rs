//! `CAN.*` rows: the op's future is dropped after its k-th pending poll, for every k up to the
//! op's own await count. Afterwards: no panic, the connection is back in the pool with no open
//! transaction, the pool serves a query, the footprint is whole or absent, invariants hold.
use std::future::Future;
use std::pin::pin;
use std::task::Poll;
use std::time::{Duration, Instant};

use loco_orm::error::Dialect;
use loco_orm::prelude::*;

use crate::judge::{self, Findings};
use crate::ops::{self, Op};
use crate::rig::{self, Env};
use crate::rows::Cancel;
use crate::scenarios::{done, Result};

pub const MAX_POINTS: usize = 400;

/// Poll `fut` until its `k`-th `Pending`, then give up (and drop it). `None`: cancelled.
async fn cancel_after<F: Future>(fut: F, k: usize) -> Option<F::Output> {
    if k == 0 {
        return None;
    }
    let mut fut = pin!(fut);
    let mut pending = 0;
    std::future::poll_fn(move |cx| {
        if let Poll::Ready(v) = fut.as_mut().poll(cx) {
            return Poll::Ready(Some(v));
        }
        pending += 1;
        if pending >= k {
            Poll::Ready(None)
        } else {
            Poll::Pending
        }
    })
    .await
}

pub async fn scenario(env: &Env, row: &Cancel, key: &str, d: Dialect) -> Result {
    let op = ops::op(&row.op, None);
    let rig = rig::open(env, key, d, |o| o).await;
    rig::warm_up(&rig.through).await;
    let mut f = Findings::default();
    let mut bad = Vec::new();
    let mut points = 0;
    for k in 0..=MAX_POINTS {
        ops::clean(&rig.direct, &op).await;
        let (db, o) = (rig.through.clone(), op.clone());
        let started = Instant::now();
        let task = tokio::spawn(async move {
            cancel_after(ops::run(&db, &o), k)
                .await
                .map(|r| r.map(|_| ()))
        });
        let joined = tokio::time::timeout(env.bound, task).await;
        let mut why: Vec<String> = Vec::new();
        let mut finished = false;
        match joined {
            Err(_) => why.push(format!("2: no end within {:?}", env.bound)),
            Ok(Err(e)) => why.push(format!("1: panic: {e}")),
            Ok(Ok(None)) => points = k,
            Ok(Ok(Some(_))) => finished = true,
        }
        if finished {
            break;
        }
        // 8: the dropped future's connection must be back with no open transaction.
        if let Err(e) = rig::recovered(&rig, &rig.through).await {
            why.push(e.replacen("6:", "8: pool:", 1).replacen("7:", "8:", 1));
        }
        let (have, total) = ops::footprint(&rig.direct, &op).await;
        if total > 0 && have != 0 && have != total {
            why.push(format!(
                "5: half applied after cancel at point {k}: {have} of {total}"
            ));
        }
        let mut g = Findings::default();
        for v in crate::fixture::invariant_violations(&rig.direct).await {
            g.fail(format!("4: {v}"));
        }
        why.extend(g.fails);
        if !why.is_empty() {
            bad.push(format!(
                "point {k} ({} ms): {}",
                started.elapsed().as_millis(),
                why.join(", ")
            ));
        }
    }
    for b in bad.iter().take(3) {
        f.fail(b.clone());
    }
    if bad.len() > 3 {
        f.fail(format!("... and {} more cancel points", bad.len() - 3));
    }
    let _ = judge::check_after;
    done(
        f,
        format!("{} cancel points, {} bad", points + 1, bad.len()),
    )
}
