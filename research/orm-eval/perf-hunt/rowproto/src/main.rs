//! A12: how much of the PG per-cell cost is loco-orm's checks, and how much is sqlx's own row API?
//! Fetches 100 rows shaped like `posts` once, then decodes them ITERS times with MODE:
//!   current  - loco-orm's `binary_cell` + oid match per cell (copied from driver/postgres.rs)
//!   direct   - per-column decoder chosen once from the first row's column types; no oid/format check per cell
//!   floor    - `try_get_raw` + `as_bytes` per cell, nothing decoded (the lowest the public API allows)
use chrono::{DateTime, Utc};
use sqlx::postgres::{PgPoolOptions, PgRow, PgValueFormat};
use sqlx::{Column, Row, TypeInfo, ValueRef};
use std::hint::black_box;

#[allow(dead_code)]
struct Post {
    id: i64,
    user_id: i64,
    title: String,
    body: Option<String>,
    votes: i64,
    published_at: Option<DateTime<Utc>>,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
}

const PG_EPOCH_MICROS: i64 = 946_684_800_000_000;
fn ts(bytes: &[u8]) -> Option<DateTime<Utc>> {
    let micros = i64::from_be_bytes(bytes.try_into().ok()?);
    DateTime::from_timestamp_micros(micros.checked_add(PG_EPOCH_MICROS)?)
}

// ---- current: copied shape of loco-orm's binary_cell + get_* ----
fn binary_cell(row: &PgRow, index: usize) -> Option<(u32, Option<&[u8]>)> {
    let raw = row.try_get_raw(index).ok()?;
    if raw.format() != PgValueFormat::Binary {
        return None;
    }
    let oid = raw.type_info().oid()?.0;
    if raw.is_null() {
        return Some((oid, None));
    }
    raw.as_bytes().ok().map(|b| (oid, Some(b)))
}
fn c_i64(row: &PgRow, i: usize) -> Option<i64> {
    match binary_cell(row, i)? {
        (20, Some(b)) => Some(i64::from_be_bytes(b.try_into().ok()?)),
        _ => None,
    }
}
fn c_str(row: &PgRow, i: usize) -> Option<Option<String>> {
    match binary_cell(row, i)? {
        (_, None) => Some(None),
        (25 | 1043, Some(b)) => Some(Some(std::str::from_utf8(b).ok()?.to_owned())),
        _ => None,
    }
}
fn c_ts(row: &PgRow, i: usize) -> Option<Option<DateTime<Utc>>> {
    match binary_cell(row, i)? {
        (_, None) => Some(None),
        (1184, Some(b)) => Some(Some(ts(b)?)),
        _ => None,
    }
}
fn current(row: &PgRow) -> Option<Post> {
    Some(Post {
        id: c_i64(row, 0)?,
        user_id: c_i64(row, 1)?,
        title: c_str(row, 2)??,
        body: c_str(row, 3)?,
        votes: c_i64(row, 4)?,
        published_at: c_ts(row, 5)?,
        created_at: c_ts(row, 6)??,
        updated_at: c_ts(row, 7)??,
    })
}

// ---- direct: same bytes, oid/format already known from the statement ----
fn bytes(row: &PgRow, i: usize) -> Option<&[u8]> {
    row.try_get_raw(i).ok()?.as_bytes().ok()
}
fn opt_bytes(row: &PgRow, i: usize) -> Option<Option<&[u8]>> {
    let raw = row.try_get_raw(i).ok()?;
    Some(raw.as_bytes().ok())
}
fn direct(row: &PgRow) -> Option<Post> {
    Some(Post {
        id: i64::from_be_bytes(bytes(row, 0)?.try_into().ok()?),
        user_id: i64::from_be_bytes(bytes(row, 1)?.try_into().ok()?),
        title: std::str::from_utf8(bytes(row, 2)?).ok()?.to_owned(),
        body: match opt_bytes(row, 3)? {
            Some(b) => Some(std::str::from_utf8(b).ok()?.to_owned()),
            None => None,
        },
        votes: i64::from_be_bytes(bytes(row, 4)?.try_into().ok()?),
        published_at: match opt_bytes(row, 5)? {
            Some(b) => Some(ts(b)?),
            None => None,
        },
        created_at: ts(bytes(row, 6)?)?,
        updated_at: ts(bytes(row, 7)?)?,
    })
}

fn floor(row: &PgRow) -> usize {
    let mut n = 0;
    for i in 0..8 {
        if let Ok(raw) = row.try_get_raw(i) {
            n += raw.as_bytes().map(|b| b.len()).unwrap_or(0);
        }
    }
    n
}

#[tokio::main(flavor = "current_thread")]
async fn main() {
    let url = std::env::var("PROTO_PG_URL").unwrap();
    let mode = std::env::var("MODE").unwrap_or_else(|_| "current".into());
    let iters: usize = std::env::var("ITERS").ok().and_then(|v| v.parse().ok()).unwrap_or(0);
    let pool = PgPoolOptions::new().max_connections(1).connect(&url).await.unwrap();
    for s in [
        "DROP TABLE IF EXISTS posts",
        "CREATE TABLE posts (id BIGSERIAL PRIMARY KEY, user_id BIGINT NOT NULL, title TEXT NOT NULL, body TEXT NULL, votes BIGINT NOT NULL DEFAULT 0, published_at TIMESTAMPTZ NULL, created_at TIMESTAMPTZ NOT NULL, updated_at TIMESTAMPTZ NOT NULL)",
        "INSERT INTO posts (user_id, title, body, votes, published_at, created_at, updated_at) SELECT 1, 'title ' || g, case when g % 3 = 0 then null else 'body text ' || g end, g, case when g % 2 = 0 then now() end, now(), now() FROM generate_series(1, 100) g",
    ] {
        sqlx::query(s).execute(&pool).await.unwrap();
    }
    let rows = sqlx::query("SELECT id, user_id, title, body, votes, published_at, created_at, updated_at FROM posts ORDER BY id LIMIT 100")
        .fetch_all(&pool)
        .await
        .unwrap();
    assert_eq!(rows[0].columns()[2].type_info().name(), "TEXT");
    let mut sink = 0usize;
    for _ in 0..iters {
        match mode.as_str() {
            "current" => {
                for r in &rows {
                    sink += black_box(current(black_box(r))).map_or(0, |p| p.title.len());
                }
            }
            "direct" => {
                for r in &rows {
                    sink += black_box(direct(black_box(r))).map_or(0, |p| p.title.len());
                }
            }
            "floor" => {
                for r in &rows {
                    sink += black_box(floor(black_box(r)));
                }
            }
            m => panic!("unknown MODE {m}"),
        }
    }
    println!("{mode} iters={iters} rows={} sink={sink}", rows.len());
}
