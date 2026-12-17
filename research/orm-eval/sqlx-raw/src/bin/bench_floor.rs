//! Floor: the same scenarios as bench.rs (BENCH_MODE=serial: b1-b5) and bench_extra.rs (BENCH_MODE=extra: c1-c12)
//! straight on the SQLite C API: one connection, statements prepared once and reused, rows decoded by hand
//! into the same structs. No async, no pool, no ORM. This is the lowest cost a Rust program can pay for the
//! same work. Env: BENCH_SQLITE=<path>, BENCH_OPS_ONLY/BENCH_OPS_RUNS as in bench_extra.
#![allow(clippy::missing_safety_doc)]
use chrono::{DateTime, NaiveDate, Utc};
use libsqlite3_sys as ffi;
use serde_json::json;
use sqlx_raw_bench::models::{Post, User};
use std::collections::HashMap;
use std::ffi::{c_char, c_int, CString};
use std::time::{Duration, Instant};

const RUNS: usize = 5;
const T0: &str = "2026-01-01 00:00:00.000000";

struct Db {
    db: *mut ffi::sqlite3,
    cache: HashMap<String, *mut ffi::sqlite3_stmt>,
}
struct Comment {
    id: i64,
    post_id: i64,
    #[allow(dead_code)]
    body: String,
    #[allow(dead_code)]
    created_at: DateTime<Utc>,
}
struct Image {
    #[allow(dead_code)]
    id: i64,
    #[allow(dead_code)]
    url: String,
    imageable_type: String,
    imageable_id: i64,
}
enum P<'a> {
    I(i64),
    T(&'a str),
    N,
}

fn parse_ts(s: &str) -> DateTime<Utc> {
    let b = s.as_bytes();
    let n = |a: usize, w: usize| b[a..a + w].iter().fold(0u32, |x, c| x * 10 + (c - b'0') as u32);
    let micros = if b.len() > 20 { n(20, (b.len() - 20).min(6)) * 10u32.pow(6 - (b.len() - 20).min(6) as u32) } else { 0 };
    NaiveDate::from_ymd_opt(n(0, 4) as i32, n(5, 2), n(8, 2))
        .and_then(|d| d.and_hms_micro_opt(n(11, 2), n(14, 2), n(17, 2), micros))
        .unwrap()
        .and_utc()
}

impl Db {
    unsafe fn open(path: &str) -> Db {
        for suffix in ["", "-wal", "-shm"] {
            let _ = std::fs::remove_file(format!("{path}{suffix}"));
        }
        let mut db = std::ptr::null_mut();
        let c = CString::new(path).unwrap();
        let rc = ffi::sqlite3_open_v2(c.as_ptr(), &mut db, ffi::SQLITE_OPEN_READWRITE | ffi::SQLITE_OPEN_CREATE | ffi::SQLITE_OPEN_NOMUTEX, std::ptr::null());
        assert_eq!(rc, 0);
        let d = Db { db, cache: HashMap::new() };
        for p in [
            "PRAGMA journal_mode=WAL", "PRAGMA synchronous=NORMAL", "PRAGMA foreign_keys=ON", "PRAGMA case_sensitive_like=ON",
            "PRAGMA mmap_size=134217728", "PRAGMA journal_size_limit=67108864", "PRAGMA cache_size=2000",
        ] {
            d.exec(p);
        }
        d
    }
    unsafe fn exec(&self, sql: &str) {
        let c = CString::new(sql).unwrap();
        let mut err: *mut c_char = std::ptr::null_mut();
        let rc = ffi::sqlite3_exec(self.db, c.as_ptr(), None, std::ptr::null_mut(), &mut err);
        assert_eq!(rc, 0, "{sql}");
    }
    /// Prepared once per distinct SQL text, then reset and rebound.
    unsafe fn stmt(&mut self, sql: &str, params: &[P]) -> *mut ffi::sqlite3_stmt {
        let db = self.db;
        let st = *self.cache.entry(sql.to_string()).or_insert_with(|| {
            let mut st = std::ptr::null_mut();
            let rc = ffi::sqlite3_prepare_v3(db, sql.as_ptr() as *const c_char, sql.len() as c_int, ffi::SQLITE_PREPARE_PERSISTENT as u32, &mut st, std::ptr::null_mut());
            assert_eq!(rc, 0, "{sql}");
            st
        });
        ffi::sqlite3_reset(st);
        for (i, p) in params.iter().enumerate() {
            let i = i as c_int + 1;
            match p {
                P::I(v) => ffi::sqlite3_bind_int64(st, i, *v),
                P::T(s) => ffi::sqlite3_bind_text(st, i, s.as_ptr() as *const c_char, s.len() as c_int, ffi::SQLITE_TRANSIENT()),
                P::N => ffi::sqlite3_bind_null(st, i),
            };
        }
        st
    }
    /// Run a statement to completion; returns changes.
    unsafe fn run(&mut self, sql: &str, params: &[P]) -> i64 {
        let st = self.stmt(sql, params);
        let rc = ffi::sqlite3_step(st);
        assert!(rc == ffi::SQLITE_DONE || rc == ffi::SQLITE_ROW, "{sql} rc={rc}");
        ffi::sqlite3_reset(st);
        ffi::sqlite3_changes(self.db) as i64
    }
    unsafe fn rows<T>(&mut self, sql: &str, params: &[P], mut f: impl FnMut(*mut ffi::sqlite3_stmt) -> T) -> Vec<T> {
        let st = self.stmt(sql, params);
        let mut out = Vec::new();
        while ffi::sqlite3_step(st) == ffi::SQLITE_ROW {
            out.push(f(st));
        }
        ffi::sqlite3_reset(st);
        out
    }
}
unsafe fn i(st: *mut ffi::sqlite3_stmt, c: c_int) -> i64 {
    ffi::sqlite3_column_int64(st, c)
}
unsafe fn t<'a>(st: *mut ffi::sqlite3_stmt, c: c_int) -> &'a str {
    let p = ffi::sqlite3_column_text(st, c);
    let n = ffi::sqlite3_column_bytes(st, c) as usize;
    std::str::from_utf8(std::slice::from_raw_parts(p, n)).unwrap()
}
unsafe fn is_null(st: *mut ffi::sqlite3_stmt, c: c_int) -> bool {
    ffi::sqlite3_column_type(st, c) == ffi::SQLITE_NULL
}
unsafe fn post(st: *mut ffi::sqlite3_stmt) -> Post {
    Post {
        id: i(st, 0),
        user_id: i(st, 1),
        title: t(st, 2).to_string(),
        body: (!is_null(st, 3)).then(|| t(st, 3).to_string()),
        votes: i(st, 4),
        published_at: (!is_null(st, 5)).then(|| parse_ts(t(st, 5))),
        created_at: parse_ts(t(st, 6)),
        updated_at: parse_ts(t(st, 7)),
    }
}
unsafe fn user(st: *mut ffi::sqlite3_stmt) -> User {
    User { id: i(st, 0), email: t(st, 1).to_string(), name: t(st, 2).to_string(), created_at: parse_ts(t(st, 3)) }
}
unsafe fn comment(st: *mut ffi::sqlite3_stmt) -> Comment {
    Comment { id: i(st, 0), post_id: i(st, 1), body: t(st, 2).to_string(), created_at: parse_ts(t(st, 3)) }
}
unsafe fn image(st: *mut ffi::sqlite3_stmt) -> Image {
    Image { id: i(st, 0), url: t(st, 1).to_string(), imageable_type: t(st, 2).to_string(), imageable_id: i(st, 3) }
}
fn in_list(prefix: &str, n: usize) -> String {
    let mut s = String::from(prefix);
    for k in 0..n {
        s.push_str(if k == 0 { "?" } else { ", ?" });
    }
    s.push(')');
    s
}
fn ids(v: &[i64]) -> Vec<P<'static>> {
    v.iter().map(|x| P::I(*x)).collect()
}
fn median(mut v: Vec<f64>) -> f64 {
    if v.is_empty() {
        return 0.0;
    }
    v.sort_by(f64::total_cmp);
    v[v.len() / 2]
}
fn runs_for(name: &str) -> usize {
    match std::env::var("BENCH_OPS_ONLY") {
        Err(_) => RUNS,
        Ok(o) if o == name => std::env::var("BENCH_OPS_RUNS").ok().and_then(|s| s.parse().ok()).unwrap_or(RUNS),
        Ok(_) => 0,
    }
}
fn med(name: &str, n: usize, mut f: impl FnMut(usize)) -> f64 {
    let mut s = Vec::new();
    for _ in 0..runs_for(name) {
        let start = Instant::now();
        for k in 0..n {
            f(k);
        }
        s.push(start.elapsed().as_secs_f64() * 1e6 / n as f64);
    }
    median(s)
}

const INS_USER: &str = "INSERT INTO users (email, name, created_at) VALUES (?, ?, ?) RETURNING id";
const INS_POST: &str = "INSERT INTO posts (user_id, title, body, votes, published_at, created_at, updated_at) VALUES (?, ?, ?, ?, ?, ?, ?)";
const INS_POST_RET: &str = "INSERT INTO posts (user_id, title, body, votes, published_at, created_at, updated_at) VALUES (?, ?, ?, ?, ?, ?, ?) RETURNING *";

unsafe fn seed(d: &mut Db) {
    for u in 0..100 {
        let uid = d.rows(INS_USER, &[P::T(&format!("u{u}@x.test")), P::T(&format!("User {u}")), P::T(T0)], |s| i(s, 0))[0];
        for p in 0..10 {
            d.run(INS_POST, &[P::I(uid), P::T(&format!("P{u}-{p}")), P::T("body"), P::I(p), P::T(T0), P::T(T0), P::T(T0)]);
        }
    }
}

unsafe fn serial(d: &mut Db) -> serde_json::Value {
    d.exec(include_str!("../../migrations/0001_init.sql"));
    seed(d);
    let b1 = med("b1", 10_000, |k| {
        let p = d.rows("SELECT * FROM posts WHERE id = ?", &[P::I((k % 1000) as i64 + 1)], |s| post(s));
        std::hint::black_box(p);
    });
    let b2 = med("b2", 1_000, |_| {
        let ps = d.rows("SELECT * FROM posts ORDER BY id LIMIT 100", &[], |s| post(s));
        assert_eq!(ps.len(), 100);
        std::hint::black_box(ps);
    });
    let b3 = med("b3", 5_000, |k| {
        let p = d.rows(INS_POST_RET, &[P::I(1), P::T(&format!("new{k}")), P::N, P::I(0), P::N, P::T(T0), P::T(T0)], |s| post(s));
        std::hint::black_box(p);
    });
    d.run("DELETE FROM posts WHERE id > 1000", &[]);
    let mut votes = 0;
    let b4 = med("b4", 5_000, |_| {
        votes += 1;
        d.run("UPDATE posts SET votes = ? WHERE id = ?", &[P::I(votes), P::I(1)]);
    });
    let b5 = med("b5", 200, |_| {
        let us = d.rows("SELECT * FROM users ORDER BY id LIMIT 100", &[], |s| user(s));
        let uid: Vec<i64> = us.iter().map(|u| u.id).collect();
        let ps = d.rows(&in_list("SELECT * FROM posts WHERE user_id IN (", uid.len()), &ids(&uid), |s| post(s));
        let mut out: Vec<(User, Vec<Post>)> = us.into_iter().map(|u| (u, Vec::new())).collect();
        let idx: HashMap<i64, usize> = out.iter().enumerate().map(|(k, (u, _))| (u.id, k)).collect();
        for p in ps {
            out[idx[&p.user_id]].1.push(p);
        }
        assert_eq!(out.len(), 100);
        assert_eq!(out[0].1.len(), 10);
        std::hint::black_box(out);
    });
    json!({"orm": "SQLite C API (floor: one connection, cached statements, hand decode)", "backend": "sqlite", "unit": "us/op (median of 5 runs)",
        "b1_find_by_pk": b1, "b2_list_100": b2, "b3_insert": b3, "b4_update_one_column": b4, "b5_eager_100_users_posts": b5})
}

const DDL: [&str; 10] = [
    "CREATE TABLE users (id INTEGER PRIMARY KEY AUTOINCREMENT, email TEXT NOT NULL UNIQUE, name TEXT NOT NULL, created_at DATETIME NOT NULL)",
    "CREATE TABLE posts (id INTEGER PRIMARY KEY AUTOINCREMENT, user_id INTEGER NOT NULL REFERENCES users(id), title TEXT NOT NULL, body TEXT NULL, votes INTEGER NOT NULL DEFAULT 0, published_at DATETIME NULL, created_at DATETIME NOT NULL, updated_at DATETIME NOT NULL)",
    "CREATE INDEX posts_user_id ON posts(user_id)",
    "CREATE TABLE comments (id INTEGER PRIMARY KEY AUTOINCREMENT, post_id INTEGER NOT NULL REFERENCES posts(id), body TEXT NOT NULL, created_at DATETIME NOT NULL)",
    "CREATE TABLE tags (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
    "CREATE TABLE taggings (id INTEGER PRIMARY KEY AUTOINCREMENT, post_id INTEGER NOT NULL REFERENCES posts(id), tag_id INTEGER NOT NULL REFERENCES tags(id))",
    "CREATE TABLE images (id INTEGER PRIMARY KEY AUTOINCREMENT, url TEXT NOT NULL, imageable_type TEXT NOT NULL, imageable_id INTEGER NOT NULL)",
    "CREATE INDEX images_imageable ON images(imageable_type, imageable_id)",
    "CREATE INDEX comments_post_id ON comments(post_id)",
    "CREATE INDEX taggings_post_id ON taggings(post_id)",
];
const MORE: [&str; 6] = [
    "CREATE INDEX taggings_tag_id ON taggings(tag_id)",
    "INSERT INTO comments (post_id, body, created_at) SELECT p.id, 'comment', '2024-01-01 00:00:00' FROM posts p, (SELECT 1 AS n UNION ALL SELECT 2 UNION ALL SELECT 3) k WHERE p.id <= 1000",
    "INSERT INTO tags (name) VALUES ('t1'),('t2'),('t3'),('t4'),('t5'),('t6'),('t7'),('t8'),('t9'),('t10'),('t11'),('t12'),('t13'),('t14'),('t15'),('t16'),('t17'),('t18'),('t19'),('t20')",
    "INSERT INTO taggings (post_id, tag_id) SELECT p.id, ((p.id * 2 + k.n) % 20) + 1 FROM posts p, (SELECT 1 AS n UNION ALL SELECT 2) k WHERE p.id <= 1000",
    "INSERT INTO images (url, imageable_type, imageable_id) SELECT 'u.png', 'User', id FROM users WHERE id <= 50",
    "INSERT INTO images (url, imageable_type, imageable_id) SELECT 'p.png', 'Post', id FROM posts WHERE id <= 50",
];

unsafe fn extra(d: &mut Db) -> serde_json::Value {
    for s in DDL.iter().take(3) {
        d.exec(s);
    }
    seed(d);
    for s in DDL.iter().skip(3) {
        d.exec(s);
    }
    for s in MORE {
        d.exec(s);
    }
    let sink = d.rows(INS_USER, &[P::T("sink@x.test"), P::T("Sink"), P::T(T0)], |s| i(s, 0))[0];
    let c1 = med("c1", 200, |_| {
        let users = d.rows("SELECT * FROM users ORDER BY id LIMIT 20", &[], |s| user(s));
        let uid: Vec<i64> = users.iter().map(|u| u.id).collect();
        let posts = d.rows(&in_list("SELECT * FROM posts WHERE user_id IN (", uid.len()), &ids(&uid), |s| post(s));
        let pid: Vec<i64> = posts.iter().map(|p| p.id).collect();
        let comments = d.rows(&in_list("SELECT * FROM comments WHERE post_id IN (", pid.len()), &ids(&pid), |s| comment(s));
        let mut by_post: HashMap<i64, Vec<Comment>> = HashMap::new();
        for c in comments {
            by_post.entry(c.post_id).or_default().push(c);
        }
        let mut by_user: HashMap<i64, Vec<(Post, Vec<Comment>)>> = HashMap::new();
        for p in posts {
            let cs = by_post.remove(&p.id).unwrap_or_default();
            by_user.entry(p.user_id).or_default().push((p, cs));
        }
        let total: usize = by_user.values().flat_map(|v| v.iter()).map(|(_, c)| c.len()).sum();
        assert_eq!(users.len(), 20);
        assert_eq!(total, 600);
        std::hint::black_box((users, by_user));
    });
    let c2 = med("c2", 200, |_| {
        let posts = d.rows("SELECT * FROM posts ORDER BY id LIMIT 100", &[], |s| post(s));
        let pid: Vec<i64> = posts.iter().map(|p| p.id).collect();
        let rows = d.rows(
            &in_list("SELECT taggings.post_id AS owner_id, tags.id, tags.name FROM taggings INNER JOIN tags ON tags.id = taggings.tag_id WHERE taggings.post_id IN (", pid.len()),
            &ids(&pid),
            |s| (i(s, 0), i(s, 1), t(s, 2).to_string()),
        );
        let mut by_post: HashMap<i64, Vec<(i64, String)>> = HashMap::new();
        for (o, id, n) in rows {
            by_post.entry(o).or_default().push((id, n));
        }
        assert_eq!(posts.len(), 100);
        assert_eq!(by_post.values().map(Vec::len).sum::<usize>(), 200);
        std::hint::black_box((posts, by_post));
    });
    let c3 = med("c3", 200, |_| {
        let images = d.rows("SELECT * FROM images ORDER BY id LIMIT 100", &[], |s| image(s));
        let uids: Vec<i64> = images.iter().filter(|x| x.imageable_type == "User").map(|x| x.imageable_id).collect();
        let pids: Vec<i64> = images.iter().filter(|x| x.imageable_type == "Post").map(|x| x.imageable_id).collect();
        let users = d.rows(&in_list("SELECT * FROM users WHERE id IN (", uids.len()), &ids(&uids), |s| user(s));
        let posts = d.rows(&in_list("SELECT * FROM posts WHERE id IN (", pids.len()), &ids(&pids), |s| post(s));
        let u: HashMap<i64, User> = users.into_iter().map(|u| (u.id, u)).collect();
        let p: HashMap<i64, Post> = posts.into_iter().map(|p| (p.id, p)).collect();
        assert_eq!(images.len(), 100);
        assert_eq!(u.len() + p.len(), 100);
        std::hint::black_box((images, u, p));
    });
    let c4 = med("c4", 500, |_| {
        let users = d.rows("SELECT DISTINCT users.* FROM users INNER JOIN posts ON posts.user_id = users.id WHERE (votes >= 5) ORDER BY users.id LIMIT 50", &[], |s| user(s));
        assert_eq!(users.len(), 50);
        std::hint::black_box(users);
    });
    let bulk = |d: &mut Db, prefix: &str, n: usize| {
        let titles: Vec<String> = (0..n).map(|k| format!("{prefix}{k}")).collect();
        let mut sql = String::from("INSERT INTO posts (user_id, title, votes, created_at, updated_at) VALUES ");
        let mut ps = Vec::with_capacity(n * 5);
        for (k, title) in titles.iter().enumerate() {
            sql.push_str(if k == 0 { "(?, ?, ?, ?, ?)" } else { ", (?, ?, ?, ?, ?)" });
            ps.extend([P::I(sink), P::T(title), P::I(0), P::T(T0), P::T(T0)]);
        }
        unsafe { assert_eq!(d.run(&sql, &ps), n as i64) };
    };
    let c5 = {
        let mut s = Vec::new();
        for _ in 0..runs_for("c5") {
            let mut total = Duration::ZERO;
            for _ in 0..10 {
                let start = Instant::now();
                bulk(d, "bulk", 1000);
                total += start.elapsed();
                d.run("DELETE FROM posts WHERE user_id = ?", &[P::I(sink)]);
            }
            s.push(total.as_secs_f64() * 1e6 / 10.0);
        }
        median(s)
    };
    let c6 = med("c6", 2_000, |_| assert_eq!(d.run("UPDATE posts SET votes = ? WHERE user_id = ?", &[P::I(7), P::I(5)]), 10));
    let c7 = {
        let mut s = Vec::new();
        for _ in 0..runs_for("c7") {
            let mut total = Duration::ZERO;
            for _ in 0..100 {
                bulk(d, "del", 100);
                let start = Instant::now();
                assert_eq!(d.run("DELETE FROM posts WHERE user_id = ?", &[P::I(sink)]), 100);
                total += start.elapsed();
            }
            s.push(total.as_secs_f64() * 1e6 / 100.0);
        }
        median(s)
    };
    let c8 = med("c8", 2_000, |_| {
        std::hint::black_box(d.rows("SELECT COUNT(*) FROM posts WHERE (votes >= 5)", &[], |s| i(s, 0)));
    });
    let c9 = med("c9", 5_000, |_| assert_eq!(d.rows("SELECT 1 AS one FROM posts WHERE user_id = ? LIMIT 1", &[P::I(5)], |s| i(s, 0)).len(), 1));
    let c10 = med("c10", 1_000, |_| {
        let v = d.rows("SELECT title FROM posts ORDER BY id LIMIT 100", &[], |s| t(s, 0).to_string());
        assert_eq!(v.len(), 100);
        std::hint::black_box(v);
    });
    let c11 = med("c11", 5_000, |k| {
        let u = d.rows("SELECT * FROM users WHERE email = ? LIMIT 1", &[P::T(&format!("u{}@x.test", k % 100))], |s| user(s));
        assert_eq!(u.len(), 1);
    });
    let c12 = med("c12", 500, |_| {
        let posts = d.rows("SELECT * FROM posts ORDER BY id LIMIT 20", &[], |s| post(s));
        let pid: Vec<i64> = posts.iter().map(|p| p.id).collect();
        let comments = d.rows(&in_list("SELECT * FROM comments WHERE post_id IN (", pid.len()), &ids(&pid), |s| comment(s));
        let mut by_post: HashMap<i64, Vec<Comment>> = HashMap::new();
        for c in comments {
            by_post.entry(c.post_id).or_default().push(c);
        }
        assert_eq!(posts.len(), 20);
        assert_eq!(by_post.values().map(Vec::len).sum::<usize>(), 60);
        std::hint::black_box((posts, by_post));
    });
    json!({"orm": "SQLite C API (floor: one connection, cached statements, hand decode)", "backend": "sqlite",
        "unit": "us/op (median of 5 runs); c5 and c7 are per batch (1000 rows / 100 rows)",
        "c1_nested_includes_3level": c1, "c2_has_many_through_includes": c2, "c3_polymorphic_includes": c3, "c4_scope_join": c4,
        "c5_insert_all_1k": c5, "c6_update_all": c6, "c7_delete_all_100": c7, "c8_count": c8, "c9_exists": c9,
        "c10_pluck_100": c10, "c11_find_by_indexed": c11, "c12_eager_load_has_many_limit": c12})
}

/// c11 on BENCH_THREADS threads (default 4), each with its own connection, for BENCH_CONC_SECS seconds; returns ops/s.
unsafe fn conc_find_by(d: &mut Db, path: &str) -> serde_json::Value {
    d.exec(include_str!("../../migrations/0001_init.sql"));
    seed(d);
    let threads: usize = std::env::var("BENCH_THREADS").ok().and_then(|s| s.parse().ok()).unwrap_or(4);
    let secs: u64 = std::env::var("BENCH_CONC_SECS").ok().and_then(|s| s.parse().ok()).unwrap_or(5);
    let mut out = serde_json::Map::new();
    for round in 0..2 {
        let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let total = std::sync::Arc::new(std::sync::atomic::AtomicU64::new(0));
        let start = Instant::now();
        let handles: Vec<_> = (0..threads)
            .map(|t| {
                let (stop, total, path) = (stop.clone(), total.clone(), path.to_string());
                std::thread::spawn(move || unsafe {
                    let mut db = std::ptr::null_mut();
                    let c = CString::new(path).unwrap();
                    assert_eq!(ffi::sqlite3_open_v2(c.as_ptr(), &mut db, if std::env::var("BENCH_RO").is_ok() { ffi::SQLITE_OPEN_READONLY } else { ffi::SQLITE_OPEN_READWRITE } | ffi::SQLITE_OPEN_NOMUTEX, std::ptr::null()), 0);
                    let mut d = Db { db, cache: HashMap::new() };
                    let (mut k, mut n) = (t * 37, 0u64);
                    while !stop.load(std::sync::atomic::Ordering::Relaxed) {
                        let u = d.rows("SELECT * FROM users WHERE email = ? LIMIT 1", &[P::T(&format!("u{}@x.test", k % 100))], |s| user(s));
                        assert_eq!(u.len(), 1);
                        k += 1;
                        n += 1;
                    }
                    total.fetch_add(n, std::sync::atomic::Ordering::Relaxed);
                })
            })
            .collect();
        std::thread::sleep(Duration::from_secs(if round == 0 { 1 } else { secs }));
        stop.store(true, std::sync::atomic::Ordering::Relaxed);
        for h in handles {
            h.join().unwrap();
        }
        if round == 1 {
            let ops = total.load(std::sync::atomic::Ordering::Relaxed) as f64 / start.elapsed().as_secs_f64();
            out.insert("c11_find_by_ops_per_s".into(), json!(ops));
            out.insert("threads".into(), json!(threads));
        }
    }
    serde_json::Value::Object(out)
}

fn main() {
    let path = std::env::var("BENCH_SQLITE").unwrap_or_else(|_| "data/bench.db".into());
    if let Some(p) = std::path::Path::new(&path).parent() {
        let _ = std::fs::create_dir_all(p);
    }
    let out = unsafe {
        let mut d = Db::open(&path);
        match std::env::var("BENCH_MODE").as_deref() {
            Ok("extra") => extra(&mut d),
            Ok("conc_find_by") => conc_find_by(&mut d, &path),
            _ => serial(&mut d),
        }
    };
    println!("{}", serde_json::to_string_pretty(&out).unwrap());
}
