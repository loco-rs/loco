use sqlx::{Connection, PgConnection, PgPool, Executor};
use std::time::Duration;
const URL: &str = "postgres://orm:orm@localhost/orm_test";

async fn probe(label: &str, c: &mut PgConnection) {
    for i in 1..=3 {
        let r = tokio::time::timeout(Duration::from_secs(5), sqlx::query_scalar::<_, i32>("SELECT 1").fetch_one(&mut *c)).await;
        match r { Ok(Ok(v)) => println!("{label} q{i}: Ok({v})"), Ok(Err(e)) => println!("{label} q{i}: Err({e})"), Err(_) => println!("{label} q{i}: HANG(5s)") }
    }
}
async fn setup(c: &mut PgConnection) {
    c.execute("CREATE TABLE IF NOT EXISTS copy_repro(id int, t text)").await.unwrap();
    c.execute("TRUNCATE copy_repro").await.unwrap();
}
const STMT: &str = "COPY copy_repro (id, t) FROM STDIN";

#[tokio::test]
async fn a_drop_after_complete_chunk() {
    let mut c = PgConnection::connect(URL).await.unwrap(); setup(&mut c).await;
    { let mut ci = c.copy_in_raw(STMT).await.unwrap(); ci.send(&b"1\tx\n"[..]).await.unwrap(); }
    probe("A", &mut c).await;
}
async fn cancelled_send(c: &mut PgConnection) {
    let mut ci = c.copy_in_raw(STMT).await.unwrap();
    let mut big = Vec::new(); while big.len() < 50_000_000 { big.extend_from_slice(b"1\txxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx\n"); }
    let r = tokio::time::timeout(Duration::from_micros(300), ci.send(&big[..])).await;
    println!("send cancelled: {}", r.is_err());
}
#[tokio::test]
async fn b_cancel_send() {
    let mut c = PgConnection::connect(URL).await.unwrap(); setup(&mut c).await;
    cancelled_send(&mut c).await;
    probe("B", &mut c).await;
}
#[tokio::test]
async fn c_tx_drop() {
    let mut c = PgConnection::connect(URL).await.unwrap(); setup(&mut c).await;
    {
        let mut tx = c.begin().await.unwrap();
        { let mut ci = tx.copy_in_raw(STMT).await.unwrap(); ci.send(&b"1\tx\n"[..]).await.unwrap(); }
        probe("C(in tx)", &mut tx).await;
    }
    probe("C(after tx drop)", &mut c).await;
}
#[tokio::test]
async fn c2_tx_cancel() {
    let mut c = PgConnection::connect(URL).await.unwrap(); setup(&mut c).await;
    {
        let mut tx = c.begin().await.unwrap();
        cancelled_send(&mut tx).await;
        probe("C2(in tx)", &mut tx).await;
    }
    probe("C2(after tx drop)", &mut c).await;
}
#[tokio::test]
async fn d_pool() {
    let pool = PgPool::connect(URL).await.unwrap();
    { let mut c = pool.acquire().await.unwrap(); setup(&mut c).await; }
    let pool = sqlx::postgres::PgPoolOptions::new().max_connections(1).acquire_timeout(Duration::from_secs(5)).connect(URL).await.unwrap();
    { let mut c = pool.acquire().await.unwrap(); cancelled_send(&mut c).await; }
    for i in 1..=3 {
        match pool.acquire().await {
            Ok(mut c) => { let r = tokio::time::timeout(Duration::from_secs(5), sqlx::query_scalar::<_, i32>("SELECT 1").fetch_one(&mut *c)).await;
              match r { Ok(Ok(v)) => println!("D q{i}: Ok({v})"), Ok(Err(e)) => println!("D q{i}: Err({e})"), Err(_) => println!("D q{i}: HANG") } }
            Err(e) => println!("D acquire{i}: Err({e})"),
        }
    }
}

#[tokio::test]
async fn d2_pool_no_test_before_acquire() {
    let pool = sqlx::postgres::PgPoolOptions::new().max_connections(1).test_before_acquire(false).acquire_timeout(Duration::from_secs(5)).connect(URL).await.unwrap();
    { let mut c = pool.acquire().await.unwrap(); setup(&mut c).await; cancelled_send(&mut c).await; }
    for i in 1..=3 {
        let mut c = pool.acquire().await.unwrap();
        match tokio::time::timeout(Duration::from_secs(5), sqlx::query_scalar::<_, i32>("SELECT 1").fetch_one(&mut *c)).await {
            Ok(Ok(v)) => println!("D2 q{i}: Ok({v})"), Ok(Err(e)) => println!("D2 q{i}: Err({e})"), Err(_) => println!("D2 q{i}: HANG") }
    }
}
