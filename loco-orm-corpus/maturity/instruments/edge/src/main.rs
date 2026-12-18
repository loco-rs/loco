//! Edge instrument, Rust side (PLAN §5A.4). Every case writes S member values through loco-orm,
//! runs one operation, and checks the answer against raw SQL on the same database (sqlx, not the
//! ORM) or an in-memory model. The `run` driver next to this crate maps the output to traces,
//! findings and result.json.
//!
//! `edge list` prints the case catalogue (no database).
//! `edge run <url> <sqlite|postgres> <seed-hex16> [deadline-seconds]` prints one JSON line per case:
//! `{"s","m","op","f","outcome","detail"}`; outcome is pass, fail or skip. With a postgres URL the
//! binary creates `mi_edge_<pid>` next to the named database and drops it on exit.

use std::fmt::Debug;
use std::future::Future;
use std::panic::AssertUnwindSafe;
use std::time::{Duration, Instant};

use futures::FutureExt;
use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;
use loco_orm::types::{Date, Timestamp};
use rust_decimal::Decimal;
use serde_json::{json, Value};

mod suites;

pub struct CreateEdge;

impl Change for CreateEdge {
    fn change(&self, s: &mut Schema) {
        s.create_table("edge_vals", |t| {
            t.id();
            t.integer("k");
            t.string("s").limit(255).null();
            t.text("t").null();
            t.small_integer("i2").null();
            t.integer("i4").null();
            t.bigint("i8").null();
            t.decimal("d", 38, 10).null();
            t.decimal("d2", 10, 2).null();
            t.double("f8").null();
            t.real("f4").null();
            t.boolean("b").null();
            t.timestamp("ts").precision(6).null();
            t.date("dt").null();
            t.json("j").null();
            t.binary("by").null();
        });
    }
}

#[model(table_name = "edge_vals")]
pub struct Val {
    pub id: Id<Val>,
    pub k: i32,
    pub s: Option<String>,
    pub t: Option<String>,
    pub i2: Option<i16>,
    pub i4: Option<i32>,
    pub i8: Option<i64>,
    #[column(decimal(38, 10))]
    pub d: Option<Decimal>,
    #[column(decimal(10, 2))]
    pub d2: Option<Decimal>,
    pub f8: Option<f64>,
    pub f4: Option<f32>,
    pub b: Option<bool>,
    #[column(precision = 6)]
    pub ts: Option<Timestamp>,
    pub dt: Option<Date>,
    pub j: Option<Value>,
    pub by: Option<Vec<u8>>,
}

/// The oracle connection: raw SQL through sqlx, never through the ORM.
#[derive(Clone)]
pub enum Raw {
    Lite(sqlx::SqlitePool),
    Pg(sqlx::PgPool),
}

impl Raw {
    pub async fn ids(&self, sql: String) -> Result<Vec<i64>, String> {
        match self {
            Raw::Lite(p) => {
                sqlx::query_scalar::<_, i64>(sqlx::AssertSqlSafe(sql))
                    .fetch_all(p)
                    .await
            }
            Raw::Pg(p) => {
                sqlx::query_scalar::<_, i64>(sqlx::AssertSqlSafe(sql))
                    .fetch_all(p)
                    .await
            }
        }
        .map_err(|e| format!("raw: {e}"))
    }
    pub async fn texts(&self, sql: String) -> Result<Vec<Option<String>>, String> {
        match self {
            Raw::Lite(p) => {
                sqlx::query_scalar::<_, Option<String>>(sqlx::AssertSqlSafe(sql))
                    .fetch_all(p)
                    .await
            }
            Raw::Pg(p) => {
                sqlx::query_scalar::<_, Option<String>>(sqlx::AssertSqlSafe(sql))
                    .fetch_all(p)
                    .await
            }
        }
        .map_err(|e| format!("raw: {e}"))
    }
    pub async fn exec(&self, sql: String) -> Result<(), String> {
        match self {
            Raw::Lite(p) => sqlx::query(sqlx::AssertSqlSafe(sql))
                .execute(p)
                .await
                .map(|_| ()),
            Raw::Pg(p) => sqlx::query(sqlx::AssertSqlSafe(sql))
                .execute(p)
                .await
                .map(|_| ()),
        }
        .map_err(|e| format!("raw: {e}"))
    }
    pub fn pg(&self) -> bool {
        matches!(self, Raw::Pg(_))
    }
}

/// What a passing case observed.
pub enum Seen {
    /// The operation succeeded and matched the oracle.
    Ok,
    /// The operation returned an error the member allows.
    Rejected(String),
}

pub struct Cx {
    pub db: Db,
    pub raw: Raw,
    pub pg: bool,
    pub seed: u64,
    pub deadline: Option<Instant>,
    pub list_only: bool,
    pub truncated: bool,
    pub n: u64,
}

fn clip(s: &str) -> String {
    if s.len() <= 400 {
        s.to_owned()
    } else {
        let mut end = 400;
        while !s.is_char_boundary(end) {
            end -= 1;
        }
        format!("{}..({} bytes)", &s[..end], s.len())
    }
}

impl Cx {
    /// Run one case: `s` the S id (without `S.`), `m` the member index, `op` a short operation
    /// name, `f` the F ids (without `F.`) the case exercises.
    pub async fn case<Fut>(&mut self, s: &str, m: usize, op: &str, f: &[&str], fut: Fut)
    where
        Fut: Future<Output = Result<Seen, String>>,
    {
        self.n += 1;
        let line = |outcome: &str, detail: String| json!({"s": s, "m": m, "op": op, "f": f, "outcome": outcome, "detail": clip(&detail)});
        if self.list_only {
            drop(fut);
            println!("{}", line("list", String::new()));
            return;
        }
        if self.truncated || self.deadline.is_some_and(|d| Instant::now() > d) {
            self.truncated = true;
            drop(fut);
            return;
        }
        let r = tokio::time::timeout(
            Duration::from_secs(120),
            AssertUnwindSafe(fut).catch_unwind(),
        )
        .await;
        let out = match r {
            Err(_) => line("fail", "timeout after 120 s".into()),
            Ok(Err(p)) => {
                let msg = p
                    .downcast_ref::<String>()
                    .cloned()
                    .or_else(|| p.downcast_ref::<&str>().map(|s| (*s).to_owned()))
                    .unwrap_or_default();
                line("fail", format!("panic: {msg}"))
            }
            Ok(Ok(Ok(Seen::Ok))) => line("pass", String::new()),
            Ok(Ok(Ok(Seen::Rejected(e)))) => line("pass", format!("rejected: {e}")),
            Ok(Ok(Err(e))) => line("fail", e),
        };
        println!("{out}");
    }

    /// Delete every row (oracle side, so a broken ORM delete cannot leak into the next case).
    pub async fn reset(&self) -> Result<(), String> {
        self.raw.exec("DELETE FROM edge_vals".into()).await
    }

    /// A deterministic permutation of `0..n` from the seed and a salt.
    pub fn perm(&self, n: usize, salt: u64) -> Vec<usize> {
        let mut x = self.seed ^ salt.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
        let mut v: Vec<usize> = (0..n).collect();
        for i in (1..n).rev() {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            v.swap(i, (x % (i as u64 + 1)) as usize);
        }
        v
    }
}

async fn connect(url: &str, pg: bool) -> (Db, Raw) {
    if pg {
        let db = Db::connect(url).await.expect("connect");
        let raw = sqlx::PgPool::connect(url).await.expect("raw connect");
        (db, Raw::Pg(raw))
    } else {
        let db = Db::connect(&format!("{url}?mode=rwc"))
            .await
            .expect("connect");
        let raw = sqlx::SqlitePool::connect(url).await.expect("raw connect");
        (db, Raw::Lite(raw))
    }
}

/// `postgres://u:p@h/db` -> (`postgres://u:p@h/`, `db`).
fn split_pg(url: &str) -> (String, String) {
    let (base, rest) = url.rsplit_once('/').expect("postgres url");
    let name = rest.split('?').next().unwrap_or("").to_owned();
    (format!("{base}/"), name)
}

#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("list") => {
            // The catalogue: the same code path with every case skipped before it runs.
            let path = std::env::temp_dir().join(format!("edge-list-{}.db", std::process::id()));
            let url = format!("sqlite:{}", path.display());
            let (db, raw) = connect(&url, false).await;
            let mut cx = Cx {
                db,
                raw,
                pg: false,
                seed: 1,
                deadline: None,
                list_only: true,
                truncated: false,
                n: 0,
            };
            suites::all(&mut cx).await;
            let _ = std::fs::remove_file(&path);
        }
        Some("run") if args.len() >= 4 => {
            let (url, dialect, seed) = (&args[1], &args[2], &args[3]);
            let seed = u64::from_str_radix(seed, 16).expect("seed: 16 hex digits");
            let deadline = args
                .get(4)
                .map(|s| Instant::now() + Duration::from_secs_f64(s.parse().expect("deadline")));
            let pg = dialect == "postgres";
            let (case_url, admin) = if pg {
                let (base, _) = split_pg(url);
                let name = format!("mi_edge_{}", std::process::id());
                let admin = sqlx::PgPool::connect(url).await.expect("admin connect");
                let _ = sqlx::query(sqlx::AssertSqlSafe(format!(
                    "DROP DATABASE IF EXISTS {name}"
                )))
                .execute(&admin)
                .await;
                sqlx::query(sqlx::AssertSqlSafe(format!("CREATE DATABASE {name}")))
                    .execute(&admin)
                    .await
                    .expect("create database");
                (format!("{base}{name}"), Some((admin, name)))
            } else {
                let p = std::path::Path::new(url.trim_start_matches("sqlite:"));
                let _ = std::fs::remove_file(p);
                (format!("sqlite:{}", p.display()), None)
            };
            let (db, raw) = connect(&case_url, pg).await;
            Migrator::new(
                &db,
                Migrations::new().add(20260101000001, "create_edge", CreateEdge),
            )
            .up()
            .await
            .expect("migrate");
            let mut cx = Cx {
                db,
                raw,
                pg,
                seed,
                deadline,
                list_only: false,
                truncated: false,
                n: 0,
            };
            suites::all(&mut cx).await;
            if cx.truncated {
                println!("{}", json!({"truncated": true}));
            }
            let Cx { db, raw, .. } = cx;
            drop(db);
            match raw {
                Raw::Pg(p) => p.close().await,
                Raw::Lite(p) => p.close().await,
            }
            if let Some((admin, name)) = admin {
                let _ = sqlx::query(sqlx::AssertSqlSafe(format!(
                    "DROP DATABASE IF EXISTS {name} WITH (FORCE)"
                )))
                .execute(&admin)
                .await;
            }
        }
        _ => {
            eprintln!("usage: edge list | edge run <url> <sqlite|postgres> <seed-hex16> [deadline-seconds]");
            std::process::exit(2);
        }
    }
}

/// Re-exported for the suites.
pub fn dbg_short<T: Debug>(v: &T) -> String {
    clip(&format!("{v:?}"))
}
