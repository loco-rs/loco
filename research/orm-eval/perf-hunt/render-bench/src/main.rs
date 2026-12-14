//! Query build + render micro-bench (PERF-HUNT item 2). No database.
//!   RB_ONLY=<name>  RB_ITERS=<n>   (callgrind: one scenario per run); RB_ALLOCS=1 prints allocations per op.
use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

use loco_orm::prelude::*;
use loco_orm::Dialect;
use loco_orm_eval_bench::{Post, User};

struct Counting;
static ALLOCS: AtomicU64 = AtomicU64::new(0);
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        ALLOCS.fetch_add(1, Ordering::Relaxed);
        unsafe { System.alloc(l) }
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        unsafe { System.dealloc(p, l) }
    }
}
#[global_allocator]
static A: Counting = Counting;

type Scenario = (&'static str, fn(Dialect) -> usize);

fn find(d: Dialect) -> usize {
    Post::query().filter(Post::id.eq(Id::<Post>::new(5))).limit(1).to_sql_with_binds(d).unwrap().0.len()
}
fn where_order_limit(d: Dialect) -> usize {
    Post::query()
        .filter(Post::user_id.eq(Id::<User>::new(3)))
        .filter(Post::votes.ge(5))
        .order_by(Post::id)
        .limit(20)
        .to_sql_with_binds(d)
        .unwrap()
        .0
        .len()
}
fn list100(d: Dialect) -> usize {
    Post::query().order_by(Post::id).limit(100).to_sql_with_binds(d).unwrap().0.len()
}
fn include(d: Dialect) -> usize {
    User::query().with(User::posts).order_by(User::id).limit(100).to_sql_with_binds(d).unwrap().0.len()
}
fn in100(d: Dialect) -> usize {
    let ids: Vec<Id<User>> = (1..=100).map(Id::<User>::new).collect();
    Post::query().filter(Post::user_id.in_list(ids)).to_sql_with_binds(d).unwrap().0.len()
}
fn build_only(_: Dialect) -> usize {
    let q = Post::query().filter(Post::user_id.eq(Id::<User>::new(3))).filter(Post::votes.ge(5)).order_by(Post::id).limit(20);
    std::hint::black_box(&q);
    1
}

const SCENARIOS: &[Scenario] = &[
    ("find", find),
    ("where_order_limit", where_order_limit),
    ("list100", list100),
    ("include", include),
    ("in100", in100),
    ("build_only", build_only),
];

fn main() {
    let only = std::env::var("RB_ONLY").ok();
    let iters: usize = std::env::var("RB_ITERS").ok().and_then(|s| s.parse().ok()).unwrap_or(20_000);
    let dialect = if std::env::var("RB_DIALECT").as_deref() == Ok("sqlite") { Dialect::Sqlite } else { Dialect::Postgres };
    for (name, f) in SCENARIOS {
        if only.as_deref().is_some_and(|o| o != *name) {
            continue;
        }
        f(dialect); // warm
        let a0 = ALLOCS.load(Ordering::Relaxed);
        let t = Instant::now();
        let mut sink = 0;
        for _ in 0..iters {
            sink += std::hint::black_box(f(dialect));
        }
        let el = t.elapsed();
        let a1 = ALLOCS.load(Ordering::Relaxed);
        println!(
            "{name:20} {:8.2} us/op  {:6.1} allocs/op  ({sink})",
            el.as_secs_f64() * 1e6 / iters as f64,
            (a1 - a0) as f64 / iters as f64
        );
    }
}
