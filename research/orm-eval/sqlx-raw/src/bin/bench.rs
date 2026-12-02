use chrono::{DateTime, Utc};
use serde_json::json;
use sqlx::{QueryBuilder, Sqlite, SqlitePool};
use sqlx_raw_bench::models::{Post, User};
use sqlx_raw_bench::{open_fresh, scenario};
use std::time::Instant;

const RUNS: usize = 5;

async fn time<F, Fut>(n: usize, mut f: F) -> anyhow::Result<f64>
where
    F: FnMut(usize) -> Fut,
    Fut: std::future::Future<Output = anyhow::Result<()>>,
{
    let mut per_op = Vec::with_capacity(RUNS);
    for _ in 0..RUNS {
        let start = Instant::now();
        for i in 0..n {
            f(i).await?;
        }
        per_op.push(start.elapsed().as_secs_f64() * 1e6 / n as f64);
    }
    per_op.sort_by(|a, b| a.partial_cmp(b).unwrap());
    Ok(per_op[RUNS / 2])
}

async fn users_with_posts(db: &SqlitePool) -> anyhow::Result<Vec<(User, Vec<Post>)>> {
    let users: Vec<User> = sqlx::query_as("SELECT * FROM users ORDER BY id LIMIT 100")
        .fetch_all(db)
        .await?;
    let mut qb: QueryBuilder<Sqlite> = QueryBuilder::new("SELECT * FROM posts WHERE user_id IN (");
    let mut sep = qb.separated(", ");
    for u in &users {
        sep.push_bind(u.id);
    }
    qb.push(")");
    let mut posts: Vec<Post> = qb.build_query_as().fetch_all(db).await?;
    let mut out: Vec<(User, Vec<Post>)> = users.into_iter().map(|u| (u, Vec::new())).collect();
    let idx: std::collections::HashMap<i64, usize> = out
        .iter()
        .enumerate()
        .map(|(i, (u, _))| (u.id, i))
        .collect();
    for p in posts.drain(..) {
        out[idx[&p.user_id]].1.push(p);
    }
    Ok(out)
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    std::fs::create_dir_all("data")?;
    let db = open_fresh("data/bench.db").await?;
    sqlx::migrate!("./migrations").run(&db).await?;
    let t0: DateTime<Utc> = "2026-01-01T00:00:00Z".parse()?;
    for u in 0..100 {
        let (uid,): (i64,) = sqlx::query_as(
            "INSERT INTO users (email, name, created_at) VALUES (?, ?, ?) RETURNING id",
        )
        .bind(format!("u{u}@x.test"))
        .bind(format!("User {u}"))
        .bind(t0)
        .fetch_one(&db)
        .await?;
        for p in 0..10 {
            scenario::insert_post(
                &db,
                uid,
                &format!("P{u}-{p}"),
                Some("body"),
                p,
                Some(t0),
                t0,
            )
            .await?;
        }
    }

    let b1 = time(10_000, |i| {
        let db = db.clone();
        async move {
            let p: Post = sqlx::query_as("SELECT * FROM posts WHERE id = ?")
                .bind((i % 1000) as i64 + 1)
                .fetch_one(&db)
                .await?;
            std::hint::black_box(p);
            Ok(())
        }
    })
    .await?;

    let b2 = time(1_000, |_| {
        let db = db.clone();
        async move {
            let ps: Vec<Post> = sqlx::query_as("SELECT * FROM posts ORDER BY id LIMIT 100")
                .fetch_all(&db)
                .await?;
            assert_eq!(ps.len(), 100);
            std::hint::black_box(ps);
            Ok(())
        }
    })
    .await?;

    let b3 = time(5_000, |i| {
        let db = db.clone();
        async move {
            let p = scenario::insert_post(&db, 1, &format!("new{i}"), None, 0, None, t0).await?;
            std::hint::black_box(p);
            Ok(())
        }
    })
    .await?;

    // restore the 100x10 data set for b4/b5 (not timed)
    sqlx::query("DELETE FROM posts WHERE id > 1000")
        .execute(&db)
        .await?;

    // b4: post loaded once; each op changes `votes` and writes that one column.
    let mut loaded: Post = sqlx::query_as("SELECT * FROM posts WHERE id = ?")
        .bind(1_i64)
        .fetch_one(&db)
        .await?;
    let mut votes = loaded.votes;
    let b4 = {
        let mut per_op = Vec::new();
        for _ in 0..RUNS {
            let start = Instant::now();
            for _ in 0..5_000 {
                votes += 1;
                loaded.votes = votes;
                sqlx::query("UPDATE posts SET votes = ? WHERE id = ?")
                    .bind(loaded.votes)
                    .bind(loaded.id)
                    .execute(&db)
                    .await?;
            }
            per_op.push(start.elapsed().as_secs_f64() * 1e6 / 5_000.0);
        }
        per_op.sort_by(|a, b| a.partial_cmp(b).unwrap());
        per_op[RUNS / 2]
    };

    let b5 = time(200, |_| {
        let db = db.clone();
        async move {
            let r = users_with_posts(&db).await?;
            assert_eq!(r.len(), 100);
            assert_eq!(r[0].1.len(), 10);
            std::hint::black_box(r);
            Ok(())
        }
    })
    .await?;

    let out = json!({
        "orm": "sqlx 0.9.1 (raw SQL, query_as + FromRow)",
        "unit": "us/op (median of 5 runs)",
        "b1_find_by_pk": b1,
        "b2_list_100": b2,
        "b3_insert": b3,
        "b4_update_one_column": b4,
        "b5_eager_100_users_posts": b5,
        "notes": "b4: post loaded once, each op = one UPDATE of `votes`; b5 = 2 statements (users, posts WHERE user_id IN (...100 binds)) + grouping in Rust"
    });
    println!("{}", serde_json::to_string_pretty(&out)?);
    Ok(())
}
