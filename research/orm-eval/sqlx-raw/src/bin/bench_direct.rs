//! SQLite "engine itself" baseline: plain C-API calls (libsqlite3-sys), one thread, one connection,
//! prepared statements prepared once and reused (reset/clear_bindings), every column copied into an
//! owned Rust value (String / i64 / Option) — the work any driver must do, without a pool, a worker
//! thread, a channel, chrono parsing or query building beyond the SQL text.
//! b1-b5 only, same data and statements as `bench`. Env: BENCH_SQLITE=<path>.
//! Connection settings = loco's (BENCH_RAW_TUNED): WAL, synchronous=NORMAL, foreign_keys, mmap_size,
//! journal_size_limit, cache_size, case_sensitive_like, busy_timeout 5s.
use libsqlite3_sys as ffi;
use serde_json::json;
use std::collections::HashMap;
use std::ffi::{c_char, c_int, CString};
use std::time::Instant;

const RUNS: usize = 5;

struct Conn {
    db: *mut ffi::sqlite3,
    stmts: HashMap<String, *mut ffi::sqlite3_stmt>,
}

#[derive(Clone, Debug)]
#[allow(dead_code)]
struct Post {
    id: i64,
    user_id: i64,
    title: String,
    body: Option<String>,
    votes: i64,
    published_at: Option<String>,
    created_at: String,
    updated_at: String,
}
#[allow(dead_code)]
struct User {
    id: i64,
    email: String,
    name: String,
    created_at: String,
}

enum P<'a> {
    I(i64),
    T(&'a str),
    N,
}

impl Conn {
    fn open(path: &str) -> Conn {
        let mut db = std::ptr::null_mut();
        let c = CString::new(path).unwrap();
        let rc = unsafe { ffi::sqlite3_open_v2(c.as_ptr(), &mut db, ffi::SQLITE_OPEN_READWRITE | ffi::SQLITE_OPEN_CREATE | ffi::SQLITE_OPEN_NOMUTEX, std::ptr::null()) };
        assert_eq!(rc, ffi::SQLITE_OK);
        let mut conn = Conn { db, stmts: HashMap::new() };
        unsafe { ffi::sqlite3_busy_timeout(db, 5000) };
        for p in [
            "PRAGMA journal_mode=WAL", "PRAGMA synchronous=NORMAL", "PRAGMA foreign_keys=ON", "PRAGMA case_sensitive_like=ON",
            "PRAGMA mmap_size=134217728", "PRAGMA journal_size_limit=67108864", "PRAGMA cache_size=2000",
        ] {
            conn.exec(p);
        }
        conn
    }
    fn exec(&mut self, sql: &str) {
        let c = CString::new(sql).unwrap();
        let rc = unsafe { ffi::sqlite3_exec(self.db, c.as_ptr(), None, std::ptr::null_mut(), std::ptr::null_mut()) };
        assert!(rc == ffi::SQLITE_OK, "{sql}: {rc}");
    }
    fn stmt(&mut self, sql: &str) -> *mut ffi::sqlite3_stmt {
        if let Some(s) = self.stmts.get(sql) {
            return *s;
        }
        let mut s = std::ptr::null_mut();
        let rc = unsafe { ffi::sqlite3_prepare_v3(self.db, sql.as_ptr() as *const c_char, sql.len() as c_int, ffi::SQLITE_PREPARE_PERSISTENT as u32, &mut s, std::ptr::null_mut()) };
        assert_eq!(rc, ffi::SQLITE_OK, "{sql}");
        self.stmts.insert(sql.to_owned(), s);
        s
    }
    /// Run a prepared statement with binds; `row` is called for every result row.
    fn run(&mut self, sql: &str, binds: &[P], mut row: impl FnMut(*mut ffi::sqlite3_stmt)) {
        let s = self.stmt(sql);
        unsafe {
            for (i, b) in binds.iter().enumerate() {
                let i = i as c_int + 1;
                match b {
                    P::I(v) => ffi::sqlite3_bind_int64(s, i, *v),
                    P::T(t) => ffi::sqlite3_bind_text(s, i, t.as_ptr() as *const c_char, t.len() as c_int, ffi::SQLITE_TRANSIENT()),
                    P::N => ffi::sqlite3_bind_null(s, i),
                };
            }
            loop {
                match ffi::sqlite3_step(s) {
                    ffi::SQLITE_ROW => row(s),
                    ffi::SQLITE_DONE => break,
                    rc => panic!("step {rc}: {sql}"),
                }
            }
            ffi::sqlite3_reset(s);
            ffi::sqlite3_clear_bindings(s);
        }
    }
}

unsafe fn text(s: *mut ffi::sqlite3_stmt, i: c_int) -> String {
    let p = ffi::sqlite3_column_text(s, i);
    let n = ffi::sqlite3_column_bytes(s, i) as usize;
    String::from_utf8_lossy(std::slice::from_raw_parts(p, n)).into_owned()
}
unsafe fn opt_text(s: *mut ffi::sqlite3_stmt, i: c_int) -> Option<String> {
    (ffi::sqlite3_column_type(s, i) != ffi::SQLITE_NULL).then(|| text(s, i))
}
unsafe fn post(s: *mut ffi::sqlite3_stmt) -> Post {
    Post { id: ffi::sqlite3_column_int64(s, 0), user_id: ffi::sqlite3_column_int64(s, 1), title: text(s, 2), body: opt_text(s, 3), votes: ffi::sqlite3_column_int64(s, 4), published_at: opt_text(s, 5), created_at: text(s, 6), updated_at: text(s, 7) }
}
unsafe fn user(s: *mut ffi::sqlite3_stmt) -> User {
    User { id: ffi::sqlite3_column_int64(s, 0), email: text(s, 1), name: text(s, 2), created_at: text(s, 3) }
}

fn time(n: usize, mut f: impl FnMut(usize)) -> f64 {
    let mut v = Vec::new();
    for _ in 0..RUNS {
        let t = Instant::now();
        for i in 0..n {
            f(i);
        }
        v.push(t.elapsed().as_secs_f64() * 1e6 / n as f64);
    }
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    v[RUNS / 2]
}

fn main() {
    // schema + data come from the same migrations and seed rows as `bench` (through sqlx, then closed)
    let path = std::env::var("BENCH_SQLITE").unwrap_or_else(|_| "data/bench.db".into());
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    rt.block_on(async {
        let db = sqlx_raw_bench::open_fresh(&path).await.unwrap();
        sqlx::migrate!("./migrations").run(&db).await.unwrap();
        let t0: chrono::DateTime<chrono::Utc> = "2026-01-01T00:00:00Z".parse().unwrap();
        for u in 0..100 {
            let (uid,): (i64,) = sqlx::query_as("INSERT INTO users (email, name, created_at) VALUES (?, ?, ?) RETURNING id").bind(format!("u{u}@x.test")).bind(format!("User {u}")).bind(t0).fetch_one(&db).await.unwrap();
            for p in 0..10 {
                sqlx_raw_bench::scenario::insert_post(&db, uid, &format!("P{u}-{p}"), Some("body"), p, Some(t0), t0).await.unwrap();
            }
        }
        db.close().await;
    });
    let mut c = Conn::open(&path);
    let t0 = "2026-01-01T00:00:00+00:00";

    let b1 = time(10_000, |i| {
        let mut out = None;
        c.run("SELECT * FROM posts WHERE id = ?", &[P::I((i % 1000) as i64 + 1)], |s| out = Some(unsafe { post(s) }));
        std::hint::black_box(out.unwrap());
    });
    let b2 = time(1_000, |_| {
        let mut v = Vec::with_capacity(100);
        c.run("SELECT * FROM posts ORDER BY id LIMIT 100", &[], |s| v.push(unsafe { post(s) }));
        assert_eq!(v.len(), 100);
        std::hint::black_box(v);
    });
    let b3 = time(5_000, |i| {
        let title = format!("new{i}");
        let mut out = None;
        c.run("INSERT INTO posts (user_id, title, body, votes, published_at, created_at, updated_at) VALUES (?, ?, ?, ?, ?, ?, ?) RETURNING *", &[P::I(1), P::T(&title), P::N, P::I(0), P::N, P::T(t0), P::T(t0)], |s| out = Some(unsafe { post(s) }));
        std::hint::black_box(out.unwrap());
    });
    c.run("DELETE FROM posts WHERE id > 1000", &[], |_| {});
    let mut votes = 0i64;
    let b4 = time(5_000, |_| {
        votes += 1;
        c.run("UPDATE posts SET votes = ? WHERE id = ?", &[P::I(votes), P::I(1)], |_| {});
    });
    let in_sql = format!("SELECT * FROM posts WHERE user_id IN ({})", vec!["?"; 100].join(", "));
    let b5 = time(200, |_| {
        let mut users = Vec::with_capacity(100);
        c.run("SELECT * FROM users ORDER BY id LIMIT 100", &[], |s| users.push(unsafe { user(s) }));
        let ids: Vec<P> = users.iter().map(|u| P::I(u.id)).collect();
        let mut out: Vec<(User, Vec<Post>)> = users.into_iter().map(|u| (u, Vec::new())).collect();
        let idx: HashMap<i64, usize> = out.iter().enumerate().map(|(i, (u, _))| (u.id, i)).collect();
        c.run(&in_sql, &ids, |s| {
            let p = unsafe { post(s) };
            out[idx[&p.user_id]].1.push(p);
        });
        assert_eq!(out.len(), 100);
        assert_eq!(out[0].1.len(), 10);
        std::hint::black_box(out);
    });
    println!("{}", serde_json::to_string_pretty(&json!({
        "orm": "direct SQLite C API (libsqlite3-sys), one thread, reused prepared statements",
        "backend": "sqlite", "unit": "us/op (median of 5 runs)",
        "b1_find_by_pk": b1, "b2_list_100": b2, "b3_insert": b3, "b4_update_one_column": b4, "b5_eager_100_users_posts": b5,
    })).unwrap());
}
