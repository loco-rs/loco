//! Benchmark: loco-orm against hand-written sqlx on the six operations an app runs all day.
//! A plain timed bench (no criterion): `harness = false`, release build, SQLite always and Postgres
//! when `ORM_PG_URL` is set. Each operation is timed in `RUNS` passes, loco and raw interleaved pass
//! by pass so machine noise is shared; the figure is the median in microseconds per call, and the
//! ratio is loco / raw. A ratio over 1.5 is flagged.
//!
//!   cargo bench -p loco-orm --features sqlite,postgres --bench against_sqlx
//!   BENCH_RUNS=9 BENCH_SCALE=2 ...     (more passes / more iterations)
//!
//! The raw side sends the statements a careful hand-written program would send (`RETURNING *`,
//! one multi-row `INSERT`, one `IN` query per preload level) and decodes from the row buffer.
#![allow(
    clippy::cast_possible_wrap,
    clippy::cast_precision_loss,
    reason = "bench counts"
)]
#![allow(clippy::doc_markdown, reason = "env var names in prose")]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::print_stdout,
    reason = "a benchmark reports on stdout and stops at the first error"
)]

use std::collections::HashMap;
use std::hint::black_box;
use std::time::Instant;

use loco_orm::prelude::*;
use loco_orm::ConnectOptions;
use sqlx::{Connection, Executor, Row};

#[model(table_name = "k17_users")]
#[has_many(posts: Post)]
pub struct User {
    pub id: Id<User>,
    pub name: String,
    pub email: String,
}

#[model(table_name = "k17_posts")]
#[belongs_to(user: User)]
#[has_many(comments: Comment)]
pub struct Post {
    pub id: Id<Post>,
    pub user_id: Id<User>,
    pub title: String,
    pub body: Option<String>,
    #[column(default)]
    pub votes: i32,
}

#[model(table_name = "k17_comments")]
#[belongs_to(post: Post)]
pub struct Comment {
    pub id: Id<Comment>,
    pub post_id: Id<Post>,
    pub body: String,
}

/// Rows of the insert_many op: 1000, or `BENCH_IM_ROWS` to look for where `COPY` pays off.
fn im_rows() -> usize {
    std::env::var("BENCH_IM_ROWS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(1000)
}

const USERS: i64 = 50;
const POSTS_PER_USER: i64 = 10;
const COMMENTS_PER_POST: i64 = 3;
const SEEDED_POSTS: i64 = USERS * POSTS_PER_USER;

/// (key, label, iterations per pass)
const OPS: [(&str, &str, usize); 6] = [
    ("find_by_pk", "find by pk", 2000),
    ("list_100", "filtered list of 100", 300),
    ("insert_one", "insert one", 1000),
    ("insert_many_1000", "insert_many of 1000", 10),
    ("update_one", "update one column", 1000),
    (
        "preload_2_levels",
        "preload 2 levels (50 users, 500 posts, 1500 comments)",
        100,
    ),
];

fn ddl(pg: bool) -> Vec<String> {
    let (pk, int, big) = if pg {
        ("BIGSERIAL PRIMARY KEY", "INTEGER", "BIGINT")
    } else {
        ("INTEGER PRIMARY KEY AUTOINCREMENT", "INTEGER", "INTEGER")
    };
    let mut v: Vec<String> = ["k17_comments", "k17_posts", "k17_users"]
        .iter()
        .map(|t| format!("DROP TABLE IF EXISTS {t}"))
        .collect();
    v.push(format!(
        "CREATE TABLE k17_users (id {pk}, name TEXT NOT NULL, email TEXT NOT NULL)"
    ));
    v.push(format!(
        "CREATE TABLE k17_posts (id {pk}, user_id {big} NOT NULL REFERENCES k17_users(id), \
         title TEXT NOT NULL, body TEXT, votes {int} NOT NULL DEFAULT 0)"
    ));
    v.push(format!(
        "CREATE TABLE k17_comments (id {pk}, post_id {big} NOT NULL REFERENCES k17_posts(id), body TEXT NOT NULL)"
    ));
    v.push("BEGIN".into());
    for u in 1..=USERS {
        v.push(format!(
            "INSERT INTO k17_users (name, email) VALUES ('user {u}', 'u{u}@example.com')"
        ));
    }
    for p in 1..=SEEDED_POSTS {
        let u = (p - 1) / POSTS_PER_USER + 1;
        v.push(format!(
            "INSERT INTO k17_posts (user_id, title, body, votes) VALUES ({u}, 'post {p}', {}, {})",
            if p % 3 == 0 {
                "NULL".to_owned()
            } else {
                format!("'body {p}'")
            },
            p % 7
        ));
        for c in 1..=COMMENTS_PER_POST {
            v.push(format!(
                "INSERT INTO k17_comments (post_id, body) VALUES ({p}, 'comment {p}.{c}')"
            ));
        }
    }
    v.push("COMMIT".into());
    v
}

/// Raw rows decoded from the buffer, the form a hand-written program that cares would use.
#[allow(dead_code)]
#[derive(Clone)]
struct RawPost {
    id: i64,
    user_id: i64,
    title: String,
    body: Option<String>,
    votes: i32,
}
#[allow(dead_code)]
struct RawComment {
    id: i64,
    post_id: i64,
    body: String,
}
#[allow(dead_code)]
struct RawUser {
    id: i64,
    name: String,
    email: String,
}

macro_rules! raw_backend {
    ($m:ident, $Pool:ty, $DB:ty, $ph:expr) => {
        mod $m {
            use super::*;
            pub type Pool = $Pool;
            const POST: &str = "id, user_id, title, body, votes";
            fn post<R: Row>(r: &R) -> RawPost
            where
                usize: sqlx::ColumnIndex<R>,
                i64: for<'d> sqlx::Decode<'d, R::Database> + sqlx::Type<R::Database>,
                i32: for<'d> sqlx::Decode<'d, R::Database> + sqlx::Type<R::Database>,
                String: for<'d> sqlx::Decode<'d, R::Database> + sqlx::Type<R::Database>,
            {
                RawPost {
                    id: r.get(0),
                    user_id: r.get(1),
                    title: r.get(2),
                    body: r.get(3),
                    votes: r.get(4),
                }
            }
            pub async fn find(p: &Pool, id: i64) -> RawPost {
                let sql = format!("SELECT {POST} FROM k17_posts WHERE id = {}", $ph(1));
                let row = sqlx::query(sqlx::AssertSqlSafe(sql))
                    .bind(id)
                    .fetch_one(p)
                    .await
                    .unwrap();
                post(&row)
            }
            pub async fn list(p: &Pool) -> Vec<RawPost> {
                let sql = format!(
                    "SELECT {POST} FROM k17_posts WHERE votes >= {} ORDER BY id ASC LIMIT {}",
                    $ph(1),
                    $ph(2)
                );
                let rows = sqlx::query(sqlx::AssertSqlSafe(sql))
                    .bind(0_i32)
                    .bind(100_i64)
                    .fetch_all(p)
                    .await
                    .unwrap();
                rows.iter().map(post).collect()
            }
            pub async fn insert(p: &Pool, i: usize) -> RawPost {
                let sql = format!(
                    "INSERT INTO k17_posts (user_id, title) VALUES ({}, {}) RETURNING {POST}",
                    $ph(1),
                    $ph(2)
                );
                let row = sqlx::query(sqlx::AssertSqlSafe(sql))
                    .bind(1_i64)
                    .bind(format!("new {i}"))
                    .fetch_one(p)
                    .await
                    .unwrap();
                post(&row)
            }
            pub async fn insert_many(p: &Pool, n: usize) -> u64 {
                let mut qb =
                    sqlx::QueryBuilder::<$DB>::new("INSERT INTO k17_posts (user_id, title) ");
                qb.push_values(0..n, |mut b, i| {
                    b.push_bind(1_i64).push_bind(format!("bulk {i}"));
                });
                qb.build().execute(p).await.unwrap().rows_affected()
            }
            pub async fn update(p: &Pool, id: i64, title: &str) -> RawPost {
                let sql = format!(
                    "UPDATE k17_posts SET title = {} WHERE id = {} RETURNING {POST}",
                    $ph(1),
                    $ph(2)
                );
                let row = sqlx::query(sqlx::AssertSqlSafe(sql))
                    .bind(title.to_owned())
                    .bind(id)
                    .fetch_one(p)
                    .await
                    .unwrap();
                post(&row)
            }
            async fn in_query(
                p: &Pool,
                head: &str,
                ids: &[i64],
            ) -> Vec<<$DB as sqlx::Database>::Row> {
                let mut qb = sqlx::QueryBuilder::<$DB>::new(head);
                qb.push(" IN (");
                let mut sep = qb.separated(", ");
                for id in ids {
                    sep.push_bind(*id);
                }
                qb.push(") ORDER BY id ASC");
                qb.build().fetch_all(p).await.unwrap()
            }
            pub async fn preload(p: &Pool) -> Vec<(RawUser, Vec<(RawPost, Vec<RawComment>)>)> {
                let sql = format!(
                    "SELECT id, name, email FROM k17_users ORDER BY id ASC LIMIT {}",
                    $ph(1)
                );
                let urows = sqlx::query(sqlx::AssertSqlSafe(sql))
                    .bind(USERS)
                    .fetch_all(p)
                    .await
                    .unwrap();
                let users: Vec<RawUser> = urows
                    .iter()
                    .map(|r| RawUser {
                        id: r.get(0),
                        name: r.get(1),
                        email: r.get(2),
                    })
                    .collect();
                let uids: Vec<i64> = users.iter().map(|u| u.id).collect();
                let prows = in_query(
                    p,
                    &format!("SELECT {POST} FROM k17_posts WHERE user_id"),
                    &uids,
                )
                .await;
                let posts: Vec<RawPost> = prows.iter().map(post).collect();
                let pids: Vec<i64> = posts.iter().map(|x| x.id).collect();
                let crows = in_query(
                    p,
                    "SELECT id, post_id, body FROM k17_comments WHERE post_id",
                    &pids,
                )
                .await;
                let mut by_post: HashMap<i64, Vec<RawComment>> = HashMap::new();
                for r in &crows {
                    let c = RawComment {
                        id: r.get(0),
                        post_id: r.get(1),
                        body: r.get(2),
                    };
                    by_post.entry(c.post_id).or_default().push(c);
                }
                let mut by_user: HashMap<i64, Vec<(RawPost, Vec<RawComment>)>> = HashMap::new();
                for x in posts {
                    let cs = by_post.remove(&x.id).unwrap_or_default();
                    by_user.entry(x.user_id).or_default().push((x, cs));
                }
                users
                    .into_iter()
                    .map(|u| {
                        let ps = by_user.remove(&u.id).unwrap_or_default();
                        (u, ps)
                    })
                    .collect()
            }
        }
    };
}
raw_backend!(
    raw_sqlite,
    sqlx::SqlitePool,
    sqlx::Sqlite,
    |n: usize| format!("?{n}")
);
raw_backend!(raw_pg, sqlx::PgPool, sqlx::Postgres, |n: usize| format!(
    "${n}"
));

enum Raw {
    Sqlite(raw_sqlite::Pool),
    Pg(raw_pg::Pool),
}

macro_rules! rawcall {
    ($raw:expr, $f:ident($($a:expr),*)) => {
        match $raw {
            Raw::Sqlite(p) => black_box(raw_sqlite::$f(p, $($a),*).await),
            Raw::Pg(p) => black_box(raw_pg::$f(p, $($a),*).await),
        }
    };
}

async fn loco_op(op: usize, db: &Db, it: usize, n: &mut u64) {
    for i in 0..it {
        match op {
            0 => {
                let id = (i as i64 % SEEDED_POSTS) + 1;
                let p = Post::find(Id::<Post>::new(id)).on(db).await.unwrap();
                assert_eq!(p.id.get(), &id);
                black_box(p);
            }
            1 => {
                let v = Post::query()
                    .filter(Post::votes.ge(0))
                    .order(Post::id.asc())
                    .limit(100)
                    .all()
                    .on(db)
                    .await
                    .unwrap();
                assert_eq!(v.len(), 100);
                black_box(v);
            }
            2 => {
                let p = Post::new()
                    .set(Post::user_id, Id::<User>::new(1))
                    .set(Post::title, format!("new {i}"))
                    .create()
                    .on(db)
                    .await
                    .unwrap();
                assert!(*p.id.get() > SEEDED_POSTS);
                black_box(p);
            }
            3 => {
                let r = Post::insert_all((0..im_rows()).map(|j| {
                    Post::new()
                        .set(Post::user_id, Id::<User>::new(1))
                        .set(Post::title, format!("bulk {j}"))
                }))
                .run()
                .on(db)
                .await
                .unwrap();
                assert_eq!(r, im_rows() as u64);
            }
            4 => {
                *n += 1;
                let title = format!("t{n}");
                // the update alone is timed on a held record: `change().update()` is one statement
                let held = HELD.with(|h| h.borrow().clone()).unwrap();
                let upd = held
                    .change()
                    .set(Post::title, title.clone())
                    .update()
                    .on(db)
                    .await
                    .unwrap();
                assert_eq!(upd.title, title);
                HELD.with(|h| *h.borrow_mut() = Some(upd));
            }
            _ => {
                let users = User::query()
                    .includes(User::posts.includes(Post::comments))
                    .order(User::id.asc())
                    .limit(USERS as u64)
                    .all()
                    .on(db)
                    .await
                    .unwrap();
                assert_eq!(users.len() as i64, USERS);
                assert_eq!(
                    users.iter().map(|u| u.posts().len()).sum::<usize>() as i64,
                    SEEDED_POSTS
                );
                black_box(users);
            }
        }
    }
}

thread_local! { static HELD: std::cell::RefCell<Option<Post>> = const { std::cell::RefCell::new(None) }; }

async fn raw_op(op: usize, raw: &Raw, it: usize, n: &mut u64) {
    for i in 0..it {
        match op {
            0 => {
                let id = (i as i64 % SEEDED_POSTS) + 1;
                let p = rawcall!(raw, find(id));
                assert_eq!(p.id, id);
            }
            1 => assert_eq!(rawcall!(raw, list()).len(), 100),
            2 => assert!(rawcall!(raw, insert(i)).id > SEEDED_POSTS),
            3 => assert_eq!(rawcall!(raw, insert_many(im_rows())), im_rows() as u64),
            4 => {
                *n += 1;
                let title = format!("t{n}");
                assert_eq!(rawcall!(raw, update(1, &title)).title, title);
            }
            _ => {
                let v = rawcall!(raw, preload());
                assert_eq!(v.len() as i64, USERS);
                assert_eq!(
                    v.iter().map(|(_, p)| p.len()).sum::<usize>() as i64,
                    SEEDED_POSTS
                );
            }
        }
    }
}

async fn cleanup(db: &Db) {
    loco_orm::raw::execute(&format!("DELETE FROM k17_posts WHERE id > {SEEDED_POSTS}"))
        .run()
        .on(db)
        .await
        .unwrap();
}

fn median(v: &mut [f64]) -> f64 {
    v.sort_by(f64::total_cmp);
    v[v.len() / 2]
}

async fn run(
    name: &str,
    url: &str,
    pg: bool,
    runs: usize,
    scale: usize,
) -> Vec<(String, f64, f64)> {
    // seed with sqlx
    let stmts = ddl(pg);
    if pg {
        let mut c = sqlx::PgConnection::connect(url).await.unwrap();
        for s in stmts {
            c.execute(sqlx::AssertSqlSafe(s)).await.unwrap();
        }
    } else {
        let mut c = sqlx::SqliteConnection::connect(url).await.unwrap();
        c.execute("PRAGMA journal_mode = WAL").await.unwrap();
        for s in stmts {
            c.execute(sqlx::AssertSqlSafe(s)).await.unwrap();
        }
    }
    let db = Db::connect_with(if pg && std::env::var_os("BENCH_NOCOPY").is_some() {
        ConnectOptions::new(url).copy_threshold(None)
    } else {
        ConnectOptions::new(url)
    })
    .await
    .unwrap();
    let raw = if pg {
        Raw::Pg(
            sqlx::postgres::PgPoolOptions::new()
                .test_before_acquire(false)
                .connect(url)
                .await
                .unwrap(),
        )
    } else {
        {
            use sqlx::sqlite::SqliteConnectOptions;
            use std::str::FromStr;
            // Same connection settings loco-orm applies, as in loco-orm-bench/raw_sqlx.rs.
            let o = SqliteConnectOptions::from_str(url)
                .unwrap()
                .foreign_keys(true)
                .row_buffer_size(50)
                .pragma("case_sensitive_like", "ON")
                .pragma("journal_mode", "WAL")
                .pragma("synchronous", "NORMAL")
                .pragma("mmap_size", "134217728")
                .pragma("journal_size_limit", "67108864")
                .pragma("cache_size", "2000");
            Raw::Sqlite(
                sqlx::sqlite::SqlitePoolOptions::new()
                    .test_before_acquire(false)
                    .connect_with(o)
                    .await
                    .unwrap(),
            )
        }
    };
    HELD.with(|h| *h.borrow_mut() = None);
    let held = Post::find(Id::<Post>::new(1)).on(&db).await.unwrap();
    HELD.with(|h| *h.borrow_mut() = Some(held));
    let (mut ln, mut rn) = (0, 0);
    let mut out = Vec::new();
    for (op, (key, label, base)) in OPS.iter().enumerate() {
        let it = (base * scale).max(1);
        // warm-up: one pass each, untimed
        loco_op(op, &db, (it / 10).max(1), &mut ln).await;
        raw_op(op, &raw, (it / 10).max(1), &mut rn).await;
        cleanup(&db).await;
        let (mut l, mut r) = (Vec::new(), Vec::new());
        for _ in 0..runs {
            let t = Instant::now();
            loco_op(op, &db, it, &mut ln).await;
            l.push(t.elapsed().as_secs_f64() * 1e6 / it as f64);
            cleanup(&db).await;
            let t = Instant::now();
            raw_op(op, &raw, it, &mut rn).await;
            r.push(t.elapsed().as_secs_f64() * 1e6 / it as f64);
            cleanup(&db).await;
        }
        let (lm, rm) = (median(&mut l), median(&mut r));
        let flag = if lm / rm > 1.5 { "  <-- over 1.5x" } else { "" };
        println!(
            "{name:<9} {label:<58} loco {lm:>10.1} us  raw {rm:>10.1} us  ratio {:>5.2}{flag}",
            lm / rm
        );
        out.push(((*key).to_owned(), lm, rm));
    }
    out
}

#[tokio::main]
async fn main() {
    let runs = std::env::var("BENCH_RUNS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(5);
    let scale = std::env::var("BENCH_SCALE")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(1);
    let dir = std::env::temp_dir().join(format!("against_sqlx-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let url = format!("sqlite://{}?mode=rwc", dir.join("k17.sqlite").display());
    let mut all = vec![("sqlite", run("sqlite", &url, false, runs, scale).await)];
    if let Ok(pg) = std::env::var("ORM_PG_URL") {
        all.push(("postgres", run("postgres", &pg, true, runs, scale).await));
    } else {
        println!("ORM_PG_URL is not set: postgres skipped");
    }
    let json: Vec<String> = all
        .iter()
        .map(|(d, rows)| {
            let ops: Vec<String> = rows
                .iter()
                .map(|(k, l, r)| {
                    format!(
                        r#""{k}":{{"loco_us":{l:.2},"sqlx_us":{r:.2},"ratio":{:.3}}}"#,
                        l / r
                    )
                })
                .collect();
            format!(r#""{d}":{{{}}}"#, ops.join(","))
        })
        .collect();
    if let Ok(path) = std::env::var("BENCH_OUT") {
        std::fs::write(path, format!("{{{}}}", json.join(","))).unwrap();
    }
    let _ = std::fs::remove_dir_all(dir);
}
