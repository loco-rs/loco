//! Diagnostic only (not part of the brief's numbers): where does sqlx-sqlite read time go?
//! Run after `bench` (reuses data/bench.db).
use sqlx::sqlite::SqliteConnectOptions;
use sqlx::{Connection, SqliteConnection, SqlitePool};
use sqlx_raw_bench::models::Post;
use std::time::Instant;

#[derive(sqlx::FromRow)]
#[allow(dead_code)]
struct PostTextTs {
    id: i64,
    user_id: i64,
    title: String,
    body: Option<String>,
    votes: i64,
    published_at: Option<String>,
    created_at: String,
    updated_at: String,
}

fn median(mut v: Vec<f64>) -> f64 {
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    v[v.len() / 2]
}

macro_rules! t {
    ($n:expr, $body:expr) => {{
        let mut runs = vec![];
        for _ in 0..5 {
            let s = Instant::now();
            for _ in 0..$n {
                $body;
            }
            runs.push(s.elapsed().as_secs_f64() * 1e6 / $n as f64);
        }
        median(runs)
    }};
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> anyhow::Result<()> {
    let opts = SqliteConnectOptions::new().filename("data/bench.db");
    let pool = SqlitePool::connect_with(opts.clone()).await?;
    let mut conn = SqliteConnection::connect_with(&opts).await?;
    let q = "SELECT * FROM posts ORDER BY id LIMIT 100";
    let a = t!(1000, {
        let v: Vec<Post> = sqlx::query_as(q).fetch_all(&pool).await?;
        std::hint::black_box(v);
    });
    let b = t!(1000, {
        let v: Vec<Post> = sqlx::query_as(q).fetch_all(&mut conn).await?;
        std::hint::black_box(v);
    });
    let c = t!(1000, {
        let v: Vec<PostTextTs> = sqlx::query_as(q).fetch_all(&mut conn).await?;
        std::hint::black_box(v);
    });
    let d = t!(10000, {
        let v: Post = sqlx::query_as("SELECT * FROM posts WHERE id = ?")
            .bind(5_i64)
            .fetch_one(&pool)
            .await?;
        std::hint::black_box(v);
    });
    let e = t!(10000, {
        let v: Post = sqlx::query_as("SELECT * FROM posts WHERE id = ?")
            .bind(5_i64)
            .fetch_one(&mut conn)
            .await?;
        std::hint::black_box(v);
    });
    let f = t!(10000, {
        let v: (i64,) = sqlx::query_as("SELECT 1").fetch_one(&mut conn).await?;
        std::hint::black_box(v);
    });
    println!(
        "{}",
        serde_json::json!({
        "list100_pool_current_thread": a, "list100_conn": b, "list100_conn_text_timestamps": c,
        "pk_pool_current_thread": d, "pk_conn": e, "select_1_conn": f })
    );
    Ok(())
}
