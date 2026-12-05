//! What every contender shares: the schema, the seed, the operation list and the timing loop.
//!
//! The database is built and seeded here, with sqlx, so every contender starts from byte-identical
//! data. Contenders only *read and write* it.

use std::path::{Path, PathBuf};

use sqlx::{Connection, Executor, Row};

/// Measured runs per operation; the reported figure is their median.
pub const RUNS: usize = 5;
/// Seeded users (ids 1..=100) and posts per user. User 101 is the sink for b3's inserts, so b5
/// always loads exactly `USERS * POSTS_PER_USER` posts.
pub const USERS: usize = 100;
pub const POSTS_PER_USER: usize = 10;
pub const SEEDED_POSTS: i64 = (USERS * POSTS_PER_USER) as i64;

/// (key in the JSON, label in the table, iterations per run).
pub const OPS: [(&str, &str, usize); 5] = [
    ("b1_find_by_pk", "b1 find by pk x10,000", 10_000),
    ("b2_list_100", "b2 list 100 ordered x1,000", 1_000),
    ("b3_insert", "b3 insert one x5,000", 5_000),
    ("b4_update_one_column", "b4 update one column x5,000", 5_000),
    ("b5_eager_100x10", "b5 eager 100 users+posts x200", 200),
];

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Backend {
    Sqlite,
    Postgres,
}

impl Backend {
    pub fn name(self) -> &'static str {
        match self {
            Backend::Sqlite => "sqlite",
            Backend::Postgres => "postgres",
        }
    }
}

/// A prepared, seeded database.
#[derive(Clone, Debug)]
pub struct Target {
    pub backend: Backend,
    /// Connection URL in sqlx form (`sqlite://path`, `postgres://...`); also accepted by loco-orm
    /// and Sea-ORM.
    pub url: String,
    /// The SQLite file (Diesel wants a path, not a URL).
    pub path: Option<PathBuf>,
}

/// Wall-clock samples of one operation, in microseconds per call.
#[derive(Clone, Debug)]
pub struct Op {
    pub median: f64,
    pub samples: Vec<f64>,
}

pub fn median(v: &[f64]) -> f64 {
    let mut v = v.to_vec();
    v.sort_by(f64::total_cmp);
    v[v.len() / 2]
}

pub fn op(samples: Vec<f64>) -> Op {
    Op {
        median: median(&samples),
        samples,
    }
}

/// `timed!(iterations, |i| expr)`: one pass of `iterations` calls, evaluating to microseconds per
/// call. `expr` may `.await` and `?`; it must assert what it got so that no run measures the wrong
/// thing. The harness (main.rs) interleaves the contenders pass by pass, so machine noise is shared
/// by all of them instead of landing on whoever ran during a busy minute.
#[macro_export]
macro_rules! timed {
    ($iters:expr, |$i:ident| $body:expr) => {{
        let iters: usize = $iters;
        let start = std::time::Instant::now();
        for $i in 0..iters {
            let _ = $body;
        }
        start.elapsed().as_secs_f64() * 1e6 / iters as f64
    }};
}

const SQLITE_DDL: [&str; 4] = [
    "DROP TABLE IF EXISTS bench_posts",
    "DROP TABLE IF EXISTS bench_users",
    "CREATE TABLE bench_users (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL, email TEXT NOT NULL)",
    "CREATE TABLE bench_posts (id INTEGER PRIMARY KEY AUTOINCREMENT, user_id INTEGER NOT NULL REFERENCES bench_users(id), \
     title TEXT NOT NULL, body TEXT, votes INTEGER NOT NULL DEFAULT 0)",
];
const POSTGRES_DDL: [&str; 4] = [
    "DROP TABLE IF EXISTS bench_posts",
    "DROP TABLE IF EXISTS bench_users",
    "CREATE TABLE bench_users (id BIGSERIAL PRIMARY KEY, name TEXT NOT NULL, email TEXT NOT NULL)",
    "CREATE TABLE bench_posts (id BIGSERIAL PRIMARY KEY, user_id BIGINT NOT NULL REFERENCES bench_users(id), \
     title TEXT NOT NULL, body TEXT, votes INTEGER NOT NULL DEFAULT 0)",
];

/// A fresh SQLite file in WAL mode under `dir`.
pub async fn prepare_sqlite(dir: &Path, name: &str) -> Result<Target, String> {
    let path = dir.join(format!("{name}.sqlite"));
    for suffix in ["", "-wal", "-shm"] {
        let _ = std::fs::remove_file(format!("{}{suffix}", path.display()));
    }
    let url = format!("sqlite://{}?mode=rwc", path.display());
    let mut conn = sqlx::SqliteConnection::connect(&url)
        .await
        .map_err(|e| e.to_string())?;
    // sqlx opens in WAL by default; the mode is stored in the file, so every contender sees it.
    conn.execute("PRAGMA journal_mode = WAL")
        .await
        .map_err(|e| e.to_string())?;
    for stmt in SQLITE_DDL
        .iter()
        .map(|s| (*s).to_owned())
        .chain(seed_statements())
    {
        conn.execute(sqlx::AssertSqlSafe(stmt))
            .await
            .map_err(|e| e.to_string())?;
    }
    conn.close().await.map_err(|e| e.to_string())?;
    Ok(Target {
        backend: Backend::Sqlite,
        url,
        path: Some(path),
    })
}

/// Fresh `bench_users` / `bench_posts` tables in the database `url` names.
pub async fn prepare_postgres(url: &str) -> Result<Target, String> {
    let mut conn = sqlx::PgConnection::connect(url)
        .await
        .map_err(|e| e.to_string())?;
    for stmt in POSTGRES_DDL
        .iter()
        .map(|s| (*s).to_owned())
        .chain(seed_statements())
    {
        conn.execute(sqlx::AssertSqlSafe(stmt))
            .await
            .map_err(|e| e.to_string())?;
    }
    conn.close().await.map_err(|e| e.to_string())?;
    Ok(Target {
        backend: Backend::Postgres,
        url: url.to_owned(),
        path: None,
    })
}

/// The seed as SQL text: 100 users, user 101 (the sink), 10 posts for each of the first 100.
/// Literal SQL: the seed is not what is measured, and it is identical for every contender.
fn seed_statements() -> Vec<String> {
    let mut v = vec!["BEGIN".to_owned()];
    for u in 0..=USERS {
        let (name, email) = if u == USERS {
            ("Sink".to_owned(), "sink@x.test".to_owned())
        } else {
            (format!("User {u}"), format!("u{u}@x.test"))
        };
        v.push(format!(
            "INSERT INTO bench_users (name, email) VALUES ('{name}', '{email}')"
        ));
    }
    for u in 0..USERS {
        for p in 0..POSTS_PER_USER {
            v.push(format!(
                "INSERT INTO bench_posts (user_id, title, body, votes) VALUES ({}, 'P{u}-{p}', 'body {u}-{p}', {p})",
                u + 1
            ));
        }
    }
    v.push("COMMIT".to_owned());
    v
}

/// Sanity check run once per contender before timing: the database holds what the seed wrote.
pub async fn verify_seed(t: &Target) -> Result<(), String> {
    let (users, posts) = match t.backend {
        Backend::Sqlite => {
            let mut c = sqlx::SqliteConnection::connect(&t.url)
                .await
                .map_err(|e| e.to_string())?;
            let u: i64 = sqlx::query("SELECT count(*) FROM bench_users")
                .fetch_one(&mut c)
                .await
                .map_err(|e| e.to_string())?
                .get(0);
            let p: i64 = sqlx::query("SELECT count(*) FROM bench_posts")
                .fetch_one(&mut c)
                .await
                .map_err(|e| e.to_string())?
                .get(0);
            (u, p)
        }
        Backend::Postgres => {
            let mut c = sqlx::PgConnection::connect(&t.url)
                .await
                .map_err(|e| e.to_string())?;
            let u: i64 = sqlx::query("SELECT count(*) FROM bench_users")
                .fetch_one(&mut c)
                .await
                .map_err(|e| e.to_string())?
                .get(0);
            let p: i64 = sqlx::query("SELECT count(*) FROM bench_posts")
                .fetch_one(&mut c)
                .await
                .map_err(|e| e.to_string())?
                .get(0);
            (u, p)
        }
    };
    if users != USERS as i64 + 1 || posts != SEEDED_POSTS {
        return Err(format!("seed is wrong: {users} users, {posts} posts"));
    }
    Ok(())
}
