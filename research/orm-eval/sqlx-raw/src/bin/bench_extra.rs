//! c1-c12 (the broader ops) on raw sqlx, SQLite and PostgreSQL, hand-written SQL + FromRow, grouping in Rust.
//! Env: BENCH_BACKEND=sqlite|postgres, BENCH_SQLITE=<path>, BENCH_PG_URL=<fresh empty db>, BENCH_POOL_CHECK=off, BENCH_RAW_CONN=1 (PG only: run on one held connection).
//! Same tables, seed and iteration counts as loco-orm/src/bin/bench.rs (BENCH_MODE=extra) and activerecord/bench.rb.
use chrono::{DateTime, Utc};
use serde_json::json;
use sqlx::{FromRow, Row};
use sqlx_raw_bench::models::{Post, User};
use std::collections::HashMap;
use std::time::{Duration, Instant};

const RUNS: usize = 5;

const EXTRA_DROP: [&str; 4] = [
    "DROP TABLE IF EXISTS images",
    "DROP TABLE IF EXISTS taggings",
    "DROP TABLE IF EXISTS tags",
    "DROP TABLE IF EXISTS comments",
];
const SQLITE_DDL: [&str; 10] = [
    "DROP TABLE IF EXISTS posts",
    "DROP TABLE IF EXISTS users",
    "CREATE TABLE users (id INTEGER PRIMARY KEY AUTOINCREMENT, email TEXT NOT NULL UNIQUE, name TEXT NOT NULL, created_at DATETIME NOT NULL)",
    "CREATE TABLE posts (id INTEGER PRIMARY KEY AUTOINCREMENT, user_id INTEGER NOT NULL REFERENCES users(id), title TEXT NOT NULL, body TEXT NULL, \
     votes INTEGER NOT NULL DEFAULT 0, published_at DATETIME NULL, created_at DATETIME NOT NULL, updated_at DATETIME NOT NULL)",
    "CREATE INDEX posts_user_id ON posts(user_id)",
    "CREATE TABLE comments (id INTEGER PRIMARY KEY AUTOINCREMENT, post_id INTEGER NOT NULL REFERENCES posts(id), body TEXT NOT NULL, created_at DATETIME NOT NULL)",
    "CREATE TABLE tags (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
    "CREATE TABLE taggings (id INTEGER PRIMARY KEY AUTOINCREMENT, post_id INTEGER NOT NULL REFERENCES posts(id), tag_id INTEGER NOT NULL REFERENCES tags(id))",
    "CREATE TABLE images (id INTEGER PRIMARY KEY AUTOINCREMENT, url TEXT NOT NULL, imageable_type TEXT NOT NULL, imageable_id INTEGER NOT NULL)",
    "CREATE INDEX images_imageable ON images(imageable_type, imageable_id)",
];
const PG_DDL: [&str; 10] = [
    "DROP TABLE IF EXISTS posts",
    "DROP TABLE IF EXISTS users",
    "CREATE TABLE users (id BIGSERIAL PRIMARY KEY, email TEXT NOT NULL UNIQUE, name TEXT NOT NULL, created_at TIMESTAMPTZ NOT NULL)",
    "CREATE TABLE posts (id BIGSERIAL PRIMARY KEY, user_id BIGINT NOT NULL REFERENCES users(id), title TEXT NOT NULL, body TEXT NULL, \
     votes BIGINT NOT NULL DEFAULT 0, published_at TIMESTAMPTZ NULL, created_at TIMESTAMPTZ NOT NULL, updated_at TIMESTAMPTZ NOT NULL)",
    "CREATE INDEX posts_user_id ON posts(user_id)",
    "CREATE TABLE comments (id BIGSERIAL PRIMARY KEY, post_id BIGINT NOT NULL REFERENCES posts(id), body TEXT NOT NULL, created_at TIMESTAMPTZ NOT NULL)",
    "CREATE TABLE tags (id BIGSERIAL PRIMARY KEY, name TEXT NOT NULL)",
    "CREATE TABLE taggings (id BIGSERIAL PRIMARY KEY, post_id BIGINT NOT NULL REFERENCES posts(id), tag_id BIGINT NOT NULL REFERENCES tags(id))",
    "CREATE TABLE images (id BIGSERIAL PRIMARY KEY, url TEXT NOT NULL, imageable_type TEXT NOT NULL, imageable_id BIGINT NOT NULL)",
    "CREATE INDEX images_imageable ON images(imageable_type, imageable_id)",
];
const INDEXES: [&str; 3] = [
    "CREATE INDEX comments_post_id ON comments(post_id)",
    "CREATE INDEX taggings_post_id ON taggings(post_id)",
    "CREATE INDEX taggings_tag_id ON taggings(tag_id)",
];
const EXTRA_SEED: [&str; 5] = [
    "INSERT INTO comments (post_id, body, created_at) SELECT p.id, 'comment', '2024-01-01 00:00:00' FROM posts p, (SELECT 1 AS n UNION ALL SELECT 2 UNION ALL SELECT 3) k WHERE p.id <= 1000",
    "INSERT INTO tags (name) VALUES ('t1'),('t2'),('t3'),('t4'),('t5'),('t6'),('t7'),('t8'),('t9'),('t10'),('t11'),('t12'),('t13'),('t14'),('t15'),('t16'),('t17'),('t18'),('t19'),('t20')",
    "INSERT INTO taggings (post_id, tag_id) SELECT p.id, ((p.id * 2 + k.n) % 20) + 1 FROM posts p, (SELECT 1 AS n UNION ALL SELECT 2) k WHERE p.id <= 1000",
    "INSERT INTO images (url, imageable_type, imageable_id) SELECT 'u.png', 'User', id FROM users WHERE id <= 50",
    "INSERT INTO images (url, imageable_type, imageable_id) SELECT 'p.png', 'Post', id FROM posts WHERE id <= 50",
];

#[allow(dead_code)]
#[derive(FromRow, Clone)]
struct Comment {
    id: i64,
    post_id: i64,
    body: String,
    created_at: DateTime<Utc>,
}
#[allow(dead_code)]
#[derive(FromRow, Clone)]
struct Tag {
    id: i64,
    name: String,
}
#[allow(dead_code)]
#[derive(FromRow, Clone)]
struct Image {
    id: i64,
    url: String,
    imageable_type: String,
    imageable_id: i64,
}

/// Profiling aid: BENCH_OPS_ONLY=<op> runs just that op, BENCH_OPS_RUNS times (default RUNS); other ops run 0 times.
fn runs_for(name: &str) -> usize {
    match std::env::var("BENCH_OPS_ONLY") {
        Err(_) => RUNS,
        Ok(only) if only == name => std::env::var("BENCH_OPS_RUNS").ok().and_then(|s| s.parse().ok()).unwrap_or(RUNS),
        Ok(_) => 0,
    }
}

fn median(mut v: Vec<f64>) -> f64 {
    if v.is_empty() {
        return 0.0;
    }
    v.sort_by(f64::total_cmp);
    v[v.len() / 2]
}

/// Executor argument for one statement: the pool (acquire per statement) or one held connection (`BENCH_RAW_CONN=1`).
macro_rules! exe_pool {
    ($d:ident) => {
        &$d
    };
}
macro_rules! exe_held {
    ($d:ident) => {
        &mut *$d
    };
}

/// Defines `run` for one backend. `$p(n)` is its placeholder for the n-th bind.
macro_rules! backend {
    ($modname:ident, $DB:ty, $Pool:ty, $ph:expr, $exe:ident) => {
        mod $modname {
            use super::*;
            use sqlx::QueryBuilder;
            type DB = $DB;
            type Pool = $Pool;
            fn ph(n: usize) -> String {
                $ph(n)
            }

            fn in_list(qb: &mut QueryBuilder<DB>, ids: &[i64]) {
                let mut sep = qb.separated(", ");
                for id in ids {
                    sep.push_bind(*id);
                }
                qb.push(")");
            }

            macro_rules! med {
                ($name:expr, $n:expr, $i:ident, $body:expr) => {{
                    let mut samples = Vec::new();
                    for _ in 0..runs_for($name) {
                        let start = Instant::now();
                        for $i in 0..$n {
                            let _ = $i;
                            $body
                        }
                        samples.push(start.elapsed().as_secs_f64() * 1e6 / ($n as f64));
                    }
                    eprintln!("  {} samples {samples:.1?}", $name);
                    median(samples)
                }};
            }

            #[allow(unused_mut)]
            pub async fn run(mut db: Pool, seed_posts: bool) -> anyhow::Result<serde_json::Value> {
                let _ = seed_posts;
                let t0: DateTime<Utc> = "2026-01-01T00:00:00Z".parse()?;
                let ins_user = format!("INSERT INTO users (email, name, created_at) VALUES ({}, {}, {}) RETURNING id", ph(1), ph(2), ph(3));
                let ins_post = format!(
                    "INSERT INTO posts (user_id, title, body, votes, published_at, created_at, updated_at) VALUES ({}, {}, {}, {}, {}, {}, {})",
                    ph(1), ph(2), ph(3), ph(4), ph(5), ph(6), ph(7)
                );
                for u in 0..100 {
                    let (uid,): (i64,) = sqlx::query_as(sqlx::AssertSqlSafe(ins_user.clone()))
                        .bind(format!("u{u}@x.test"))
                        .bind(format!("User {u}"))
                        .bind(t0)
                        .fetch_one($exe!(db))
                        .await?;
                    for p in 0..10 {
                        sqlx::query(sqlx::AssertSqlSafe(ins_post.clone()))
                            .bind(uid)
                            .bind(format!("P{u}-{p}"))
                            .bind(Some("body"))
                            .bind(p as i64)
                            .bind(Some(t0))
                            .bind(t0)
                            .bind(t0)
                            .execute($exe!(db))
                            .await?;
                    }
                }
                for stmt in INDEXES {
                    sqlx::query(stmt).execute($exe!(db)).await?;
                }
                for stmt in EXTRA_SEED {
                    sqlx::query(stmt).execute($exe!(db)).await?;
                }
                let (sink,): (i64,) = sqlx::query_as(sqlx::AssertSqlSafe(ins_user.clone())).bind("sink@x.test").bind("Sink").bind(t0).fetch_one($exe!(db)).await?;

                let s_users20 = "SELECT * FROM users ORDER BY id LIMIT 20";
                let c1 = {
                    let mut samples = Vec::new();
                    for _ in 0..runs_for("c1") {
                        let start = Instant::now();
                        for _ in 0..200 {
                            let users: Vec<User> = sqlx::query_as(s_users20).fetch_all($exe!(db)).await?;
                            let ids: Vec<i64> = users.iter().map(|u| u.id).collect();
                            let mut qb: QueryBuilder<DB> = QueryBuilder::new("SELECT * FROM posts WHERE user_id IN (");
                            in_list(&mut qb, &ids);
                            let posts: Vec<Post> = qb.build_query_as().fetch_all($exe!(db)).await?;
                            let pids: Vec<i64> = posts.iter().map(|p| p.id).collect();
                            let mut qb: QueryBuilder<DB> = QueryBuilder::new("SELECT * FROM comments WHERE post_id IN (");
                            in_list(&mut qb, &pids);
                            let comments: Vec<Comment> = qb.build_query_as().fetch_all($exe!(db)).await?;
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
                        }
                        samples.push(start.elapsed().as_secs_f64() * 1e6 / 200.0);
                    }
                    eprintln!("  c1 samples {samples:.1?}");
                    median(samples)
                };
                let c2 = {
                    let mut samples = Vec::new();
                    for _ in 0..runs_for("c2") {
                        let start = Instant::now();
                        for _ in 0..200 {
                            let posts: Vec<Post> = sqlx::query_as("SELECT * FROM posts ORDER BY id LIMIT 100").fetch_all($exe!(db)).await?;
                            let ids: Vec<i64> = posts.iter().map(|p| p.id).collect();
                            let mut qb: QueryBuilder<DB> = QueryBuilder::new(
                                "SELECT taggings.post_id AS owner_id, tags.id, tags.name FROM taggings INNER JOIN tags ON tags.id = taggings.tag_id WHERE taggings.post_id IN (",
                            );
                            in_list(&mut qb, &ids);
                            let rows = qb.build().fetch_all($exe!(db)).await?;
                            let mut by_post: HashMap<i64, Vec<Tag>> = HashMap::new();
                            for r in rows {
                                by_post.entry(r.get(0)).or_default().push(Tag { id: r.get(1), name: r.get(2) });
                            }
                            assert_eq!(posts.len(), 100);
                            assert_eq!(by_post.values().map(Vec::len).sum::<usize>(), 200);
                            std::hint::black_box((posts, by_post));
                        }
                        samples.push(start.elapsed().as_secs_f64() * 1e6 / 200.0);
                    }
                    eprintln!("  c2 samples {samples:.1?}");
                    median(samples)
                };
                let c3 = {
                    let mut samples = Vec::new();
                    for _ in 0..runs_for("c3") {
                        let start = Instant::now();
                        for _ in 0..200 {
                            let images: Vec<Image> = sqlx::query_as("SELECT * FROM images ORDER BY id LIMIT 100").fetch_all($exe!(db)).await?;
                            let uids: Vec<i64> = images.iter().filter(|i| i.imageable_type == "User").map(|i| i.imageable_id).collect();
                            let pids: Vec<i64> = images.iter().filter(|i| i.imageable_type == "Post").map(|i| i.imageable_id).collect();
                            let mut qb: QueryBuilder<DB> = QueryBuilder::new("SELECT * FROM users WHERE id IN (");
                            in_list(&mut qb, &uids);
                            let users: Vec<User> = qb.build_query_as().fetch_all($exe!(db)).await?;
                            let mut qb: QueryBuilder<DB> = QueryBuilder::new("SELECT * FROM posts WHERE id IN (");
                            in_list(&mut qb, &pids);
                            let posts: Vec<Post> = qb.build_query_as().fetch_all($exe!(db)).await?;
                            let u: HashMap<i64, User> = users.into_iter().map(|u| (u.id, u)).collect();
                            let p: HashMap<i64, Post> = posts.into_iter().map(|p| (p.id, p)).collect();
                            assert_eq!(images.len(), 100);
                            assert_eq!(u.len() + p.len(), 100);
                            std::hint::black_box((images, u, p));
                        }
                        samples.push(start.elapsed().as_secs_f64() * 1e6 / 200.0);
                    }
                    eprintln!("  c3 samples {samples:.1?}");
                    median(samples)
                };
                let c4 = med!("c4", 500, i, {
                    let users: Vec<User> = sqlx::query_as(
                        "SELECT DISTINCT users.* FROM users INNER JOIN posts ON posts.user_id = users.id WHERE (votes >= 5) ORDER BY users.id LIMIT 50",
                    )
                    .fetch_all($exe!(db))
                    .await?;
                    assert_eq!(users.len(), 50);
                    std::hint::black_box(users);
                });
                let del_sink = format!("DELETE FROM posts WHERE user_id = {}", ph(1));
                let c5 = {
                    let mut samples = Vec::new();
                    for _ in 0..runs_for("c5") {
                        let mut total = Duration::ZERO;
                        for _ in 0..10 {
                            let rows: Vec<(String,)> = (0..1000).map(|i| (format!("bulk{i}"),)).collect();
                            let start = Instant::now();
                            let mut qb: QueryBuilder<DB> =
                                QueryBuilder::new("INSERT INTO posts (user_id, title, votes, created_at, updated_at) ");
                            qb.push_values(rows.iter(), |mut b, (title,)| {
                                b.push_bind(sink).push_bind(title.as_str()).push_bind(0i64).push_bind(t0).push_bind(t0);
                            });
                            let n = qb.build().execute($exe!(db)).await?.rows_affected();
                            total += start.elapsed();
                            assert_eq!(n, 1000);
                            sqlx::query(sqlx::AssertSqlSafe(del_sink.clone())).bind(sink).execute($exe!(db)).await?;
                        }
                        samples.push(total.as_secs_f64() * 1e6 / 10.0);
                    }
                    eprintln!("  c5 samples {samples:.1?}");
                    median(samples)
                };
                let upd = format!("UPDATE posts SET votes = {} WHERE user_id = {}", ph(1), ph(2));
                let c6 = med!("c6", 2_000, i, {
                    let n = sqlx::query(sqlx::AssertSqlSafe(upd.clone())).bind(7i64).bind(5i64).execute($exe!(db)).await?.rows_affected();
                    assert_eq!(n, 10);
                });
                let c7 = {
                    let mut samples = Vec::new();
                    for _ in 0..runs_for("c7") {
                        let mut total = Duration::ZERO;
                        for _ in 0..100 {
                            let rows: Vec<(String,)> = (0..100).map(|i| (format!("del{i}"),)).collect();
                            let mut qb: QueryBuilder<DB> =
                                QueryBuilder::new("INSERT INTO posts (user_id, title, votes, created_at, updated_at) ");
                            qb.push_values(rows.iter(), |mut b, (title,)| {
                                b.push_bind(sink).push_bind(title.as_str()).push_bind(0i64).push_bind(t0).push_bind(t0);
                            });
                            qb.build().execute($exe!(db)).await?;
                            let start = Instant::now();
                            let n = sqlx::query(sqlx::AssertSqlSafe(del_sink.clone())).bind(sink).execute($exe!(db)).await?.rows_affected();
                            total += start.elapsed();
                            assert_eq!(n, 100);
                        }
                        samples.push(total.as_secs_f64() * 1e6 / 100.0);
                    }
                    eprintln!("  c7 samples {samples:.1?}");
                    median(samples)
                };
                let c8_sql = format!("SELECT COUNT(*) FROM posts WHERE (votes >= {})", ph(1));
                let c8 = med!("c8", 2_000, i, {
                    let (n,): (i64,) = sqlx::query_as(sqlx::AssertSqlSafe(c8_sql.clone())).bind(5i64).fetch_one($exe!(db)).await?;
                    std::hint::black_box(n);
                });
                let ex = format!("SELECT 1 AS one FROM posts WHERE user_id = {} LIMIT 1", ph(1));
                let c9 = med!("c9", 5_000, i, {
                    let r: Option<(i32,)> = sqlx::query_as(sqlx::AssertSqlSafe(ex.clone())).bind(5i64).fetch_optional($exe!(db)).await?;
                    assert!(r.is_some());
                });
                let c10 = med!("c10", 1_000, i, {
                    let titles: Vec<(String,)> = sqlx::query_as("SELECT title FROM posts ORDER BY id LIMIT 100").fetch_all($exe!(db)).await?;
                    assert_eq!(titles.len(), 100);
                    std::hint::black_box(titles);
                });
                let by_email = format!("SELECT * FROM users WHERE email = {} LIMIT 1", ph(1));
                let c11 = med!("c11", 5_000, i, {
                    let u: Option<User> = sqlx::query_as(sqlx::AssertSqlSafe(by_email.clone())).bind(format!("u{}@x.test", i % 100)).fetch_optional($exe!(db)).await?;
                    assert!(u.is_some());
                });
                // c12: 20 posts with their comments: two statements (posts under the limit, then their comments), grouped in Rust.
                let c12 = med!("c12", 500, i, {
                    let posts: Vec<Post> = sqlx::query_as("SELECT * FROM posts ORDER BY id LIMIT 20").fetch_all($exe!(db)).await?;
                    let pids: Vec<i64> = posts.iter().map(|p| p.id).collect();
                    let mut qb: QueryBuilder<DB> = QueryBuilder::new("SELECT * FROM comments WHERE post_id IN (");
                    in_list(&mut qb, &pids);
                    let comments: Vec<Comment> = qb.build_query_as().fetch_all($exe!(db)).await?;
                    let mut by_post: HashMap<i64, Vec<Comment>> = HashMap::new();
                    for c in comments {
                        by_post.entry(c.post_id).or_default().push(c);
                    }
                    assert_eq!(posts.len(), 20);
                    assert_eq!(by_post.values().map(Vec::len).sum::<usize>(), 60);
                    std::hint::black_box((posts, by_post));
                });
                // c12b: the Rails shape of c12, two statements: the DISTINCT id select under the limit, then
                // one joined select (posts LEFT OUTER JOIN comments) narrowed to those ids; grouped in Rust.
                let c12b = med!("c12b", 500, i, {
                    let ids: Vec<i64> = sqlx::query_scalar("SELECT DISTINCT posts.id AS alias_0, posts.id FROM posts ORDER BY posts.id ASC LIMIT 20")
                        .fetch_all($exe!(db))
                        .await?;
                    let mut qb: QueryBuilder<DB> = QueryBuilder::new(
                        "SELECT posts.id, posts.user_id, posts.title, posts.body, posts.votes, posts.published_at, posts.created_at, posts.updated_at, \
                         comments.id, comments.post_id, comments.body, comments.created_at \
                         FROM posts LEFT OUTER JOIN comments ON comments.post_id = posts.id WHERE posts.id IN (",
                    );
                    in_list(&mut qb, &ids);
                    qb.push(" ORDER BY posts.id ASC");
                    let rows = qb.build().fetch_all($exe!(db)).await?;
                    let mut posts: Vec<Post> = Vec::new();
                    let mut by_post: HashMap<i64, Vec<Comment>> = HashMap::new();
                    for r in &rows {
                        let pid: i64 = r.try_get(0)?;
                        if posts.last().map(|p| p.id) != Some(pid) {
                            posts.push(Post {
                                id: pid,
                                user_id: r.try_get(1)?,
                                title: r.try_get(2)?,
                                body: r.try_get(3)?,
                                votes: r.try_get(4)?,
                                published_at: r.try_get(5)?,
                                created_at: r.try_get(6)?,
                                updated_at: r.try_get(7)?,
                            });
                        }
                        if let Some(cid) = r.try_get::<Option<i64>, _>(8)? {
                            by_post.entry(pid).or_default().push(Comment { id: cid, post_id: r.try_get(9)?, body: r.try_get(10)?, created_at: r.try_get(11)? });
                        }
                    }
                    assert_eq!(posts.len(), 20);
                    assert_eq!(by_post.values().map(Vec::len).sum::<usize>(), 60);
                    std::hint::black_box((posts, by_post));
                });
                Ok(json!({
                    "orm": "sqlx 0.9.1 (raw SQL, query_as + FromRow, grouping in Rust)",
                    "unit": "us/op (median of 5 runs); c5 and c7 are per batch (1000 rows / 100 rows)",
                    "c1_nested_includes_3level": c1,
                    "c2_has_many_through_includes": c2,
                    "c3_polymorphic_includes": c3,
                    "c4_scope_join": c4,
                    "c5_insert_all_1k": c5,
                    "c6_update_all": c6,
                    "c7_delete_all_100": c7,
                    "c8_count": c8,
                    "c9_exists": c9,
                    "c10_pluck_100": c10,
                    "c11_find_by_indexed": c11,
                    "c12_eager_load_has_many_limit": c12,
                    "c12b_eager_load_two_statements": c12b,
                }))
            }
        }
    };
}

backend!(sqlite_run, sqlx::Sqlite, sqlx::SqlitePool, |_n: usize| "?".to_string(), exe_pool);
backend!(pg_run, sqlx::Postgres, sqlx::PgPool, |n: usize| format!("${n}"), exe_pool);
backend!(pg_held_run, sqlx::Postgres, sqlx::pool::PoolConnection<sqlx::Postgres>, |n: usize| format!("${n}"), exe_held);

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let backend = std::env::var("BENCH_BACKEND").unwrap_or_else(|_| "sqlite".into());
    let mut out = if backend == "postgres" {
        let url = std::env::var("BENCH_PG_URL")?;
        let check = std::env::var("BENCH_POOL_CHECK").map(|v| v != "off").unwrap_or(true);
        let db = sqlx::postgres::PgPoolOptions::new().max_connections(32).test_before_acquire(check).connect(&url).await?;
        for stmt in EXTRA_DROP.iter().chain(PG_DDL.iter()) {
            sqlx::query(*stmt).execute(&db).await?;
        }
        if std::env::var_os("BENCH_RAW_CONN").is_some() {
            // Floor: one connection checked out once, no pool acquire/release per statement.
            let conn = db.acquire().await?;
            let mut v = pg_held_run::run(conn, true).await?;
            v["mode"] = json!("held connection (no pool per op)");
            v
        } else {
            pg_run::run(db, true).await?
        }
    } else {
        let path = std::env::var("BENCH_SQLITE").unwrap_or_else(|_| "data/bench.db".into());
        if let Some(d) = std::path::Path::new(&path).parent() {
            std::fs::create_dir_all(d)?;
        }
        let db = sqlx_raw_bench::open_fresh(&path).await?;
        for stmt in EXTRA_DROP.iter().chain(SQLITE_DDL.iter()) {
            sqlx::query(*stmt).execute(&db).await?;
        }
        sqlite_run::run(db, true).await?
    };
    out["backend"] = json!(backend);
    println!("{}", serde_json::to_string_pretty(&out)?);
    Ok(())
}
