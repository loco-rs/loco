//! Auction seed over raw sqlx (CONVENTIONS section 1): 8 users, 12 auctions, bids, watchers.
//! Pure functions of the ids, so SQLite and PostgreSQL get the same rows.

#![allow(dead_code)]

#[path = "../seedvary.rs"]
mod seedvary;

use chrono::{DateTime, NaiveDateTime};
use sqlx::{Connection, SqliteConnection};

pub const NOW_SECS: i64 = 1_772_366_400; // 2026-03-01T12:00:00Z

pub fn at(off: i64) -> NaiveDateTime {
    DateTime::from_timestamp(NOW_SECS + off, 0)
        .unwrap()
        .naive_utc()
}

pub fn ts(off: i64) -> String {
    at(off).format("%Y-%m-%d %H:%M:%S.000000").to_string()
}

pub struct A {
    pub id: i64,
    pub seller: i64,
    pub reserve: Option<i64>,
    pub ends_off: i64,
    pub n_bids: i64,
}

pub fn auctions() -> Vec<A> {
    (1..=12)
        .map(|i| A {
            id: i,
            seller: i % 3 + 1,
            reserve: (i % 2 == 0).then_some(5000 + i * 100),
            ends_off: (i - 6) * 3600,
            n_bids: i % 4 + 1,
        })
        .collect()
}

/// `(bidder, amount_cents)` of bid `j` (0-based) on auction `i`.
pub fn bid(i: i64, j: i64) -> (i64, i64) {
    ((i + j) % 5 + 4, 1000 + 700 * (j + 1) + i * 10)
}

pub fn watching(i: i64, u: i64) -> bool {
    (i + u) % 3 == 0
}

pub async fn seed_with(
    url: &str,
    _seed: u64,
    _scale: u32,
    _shapes: &[String],
) -> Result<(), sqlx::Error> {
    seed_with_base(url, _seed, _scale, _shapes).await?;
    seedvary::vary(url).await
}

async fn seed_with_base(
    url: &str,
    _seed: u64,
    _scale: u32,
    _shapes: &[String],
) -> Result<(), sqlx::Error> {
    let mut c = SqliteConnection::connect(url).await?;
    sqlx::query("PRAGMA foreign_keys = ON")
        .execute(&mut c)
        .await?;
    let mut tx = c.begin().await?;
    for u in 1..=8i64 {
        let n: i64 = auctions()
            .iter()
            .map(|a| (0..a.n_bids).filter(|j| bid(a.id, *j).0 == u).count() as i64)
            .sum();
        sqlx::query(
            "INSERT INTO users (id,name,bids_count,created_at,updated_at) VALUES (?,?,?,?,?)",
        )
        .bind(u)
        .bind(format!("user{u}"))
        .bind(n)
        .bind(ts(-86400))
        .bind(ts(-86400))
        .execute(&mut *tx)
        .await?;
    }
    for a in auctions() {
        let (hb, hp) = bid(a.id, a.n_bids - 1);
        let w = (1..=8).filter(|u| watching(a.id, *u)).count() as i64;
        sqlx::query("INSERT INTO auctions (id,seller_id,title,start_price_cents,reserve_price_cents,current_price_cents,high_bidder_id,ends_at,status,bids_count,watchers_count,lock_version,created_at,updated_at) VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?,?)")
            .bind(a.id).bind(a.seller).bind(format!("lot {}", a.id)).bind(1000i64).bind(a.reserve)
            .bind(hp).bind(hb).bind(ts(a.ends_off)).bind("open").bind(a.n_bids).bind(w).bind(a.n_bids)
            .bind(ts(-86400)).bind(ts(-86400))
            .execute(&mut *tx).await?;
        for j in 0..a.n_bids {
            let (b, amt) = bid(a.id, j);
            sqlx::query(
                "INSERT INTO bids (auction_id,bidder_id,amount_cents,created_at) VALUES (?,?,?,?)",
            )
            .bind(a.id)
            .bind(b)
            .bind(amt)
            .bind(ts(-3600 + j * 60))
            .execute(&mut *tx)
            .await?;
        }
        for u in (1..=8).filter(|u| watching(a.id, *u)) {
            sqlx::query("INSERT INTO watchings (auction_id,user_id) VALUES (?,?)")
                .bind(a.id)
                .bind(u)
                .execute(&mut *tx)
                .await?;
        }
    }
    tx.commit().await
}

pub async fn seed_pg(url: &str) -> Result<(), sqlx::Error> {
    use sqlx::PgConnection;
    let mut c = PgConnection::connect(url).await?;
    let mut tx = c.begin().await?;
    for u in 1..=8i64 {
        let n: i64 = auctions()
            .iter()
            .map(|a| (0..a.n_bids).filter(|j| bid(a.id, *j).0 == u).count() as i64)
            .sum();
        sqlx::query(
            "INSERT INTO users (id,name,bids_count,created_at,updated_at) VALUES ($1,$2,$3,$4,$5)",
        )
        .bind(u)
        .bind(format!("user{u}"))
        .bind(n as i32)
        .bind(at(-86400))
        .bind(at(-86400))
        .execute(&mut *tx)
        .await?;
    }
    for a in auctions() {
        let (hb, hp) = bid(a.id, a.n_bids - 1);
        let w = (1..=8).filter(|u| watching(a.id, *u)).count() as i32;
        sqlx::query("INSERT INTO auctions (id,seller_id,title,start_price_cents,reserve_price_cents,current_price_cents,high_bidder_id,ends_at,status,bids_count,watchers_count,lock_version,created_at,updated_at) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14)")
            .bind(a.id).bind(a.seller).bind(format!("lot {}", a.id)).bind(1000i64).bind(a.reserve)
            .bind(hp).bind(hb).bind(at(a.ends_off)).bind("open").bind(a.n_bids as i32).bind(w).bind(a.n_bids as i32)
            .bind(at(-86400)).bind(at(-86400))
            .execute(&mut *tx).await?;
        for j in 0..a.n_bids {
            let (b, amt) = bid(a.id, j);
            sqlx::query("INSERT INTO bids (auction_id,bidder_id,amount_cents,created_at) VALUES ($1,$2,$3,$4)")
                .bind(a.id).bind(b).bind(amt).bind(at(-3600 + j * 60)).execute(&mut *tx).await?;
        }
        for u in (1..=8).filter(|u| watching(a.id, *u)) {
            sqlx::query("INSERT INTO watchings (auction_id,user_id) VALUES ($1,$2)")
                .bind(a.id)
                .bind(u)
                .execute(&mut *tx)
                .await?;
        }
    }
    sqlx::query("SELECT setval(pg_get_serial_sequence('users','id'), 8)")
        .execute(&mut *tx)
        .await?;
    sqlx::query("SELECT setval(pg_get_serial_sequence('auctions','id'), 12)")
        .execute(&mut *tx)
        .await?;
    sqlx::query("SELECT setval(pg_get_serial_sequence('bids','id'), (SELECT MAX(id) FROM bids))")
        .execute(&mut *tx)
        .await?;
    tx.commit().await
}
