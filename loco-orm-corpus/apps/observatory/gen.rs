//! Observatory seed over raw sqlx (CONVENTIONS section 1). Fixed data, no randomness. Four stations;
//! stations 1 to 3 carry 48 hourly `pm25` samples ending at `NOW`. The PostgreSQL-only tables start empty.

#[path = "../seedvary.rs"]
mod seedvary;

use chrono::{Duration, NaiveDateTime};
use sqlx::{Connection, SqliteConnection};

pub const NOW: &str = "2026-06-01 12:00:00";
const FMT: &str = "%Y-%m-%d %H:%M:%S%.f";

pub fn ts(s: &str) -> NaiveDateTime {
    NaiveDateTime::parse_from_str(s, FMT).unwrap()
}
pub fn fmt(t: NaiveDateTime) -> String {
    t.format(if t.and_utc().timestamp_subsec_micros() == 0 {
        "%Y-%m-%d %H:%M:%S"
    } else {
        "%Y-%m-%d %H:%M:%S%.6f"
    })
    .to_string()
}

/// (id, code, name, kind)
const STATIONS: &[(i64, &str, &str, &str)] = &[
    (1, "OBS-A", "Harbour mast", "air"),
    (2, "OBS-B", "Ridge tower", "air"),
    (3, "OBS-C", "Valley floor", "air"),
    (4, "OBS-D", "Spare unit", "water"),
];

pub async fn seed(url: &str) -> Result<(), sqlx::Error> {
    seed_base(url).await?;
    seedvary::vary(url).await
}

async fn seed_base(url: &str) -> Result<(), sqlx::Error> {
    let mut c = SqliteConnection::connect(url).await?;
    sqlx::query("PRAGMA foreign_keys = ON")
        .execute(&mut c)
        .await?;
    let mut tx = c.begin().await?;
    for (id, code, name, kind) in STATIONS {
        sqlx::query("INSERT INTO stations (id, code, name, kind, installed_at) VALUES (?,?,?,?,?)")
            .bind(id)
            .bind(code)
            .bind(name)
            .bind(kind)
            .bind(NOW)
            .execute(&mut *tx)
            .await?;
    }
    let now = ts(NOW);
    let mut id = 1i64;
    for st in 1..=3i64 {
        for n in 0..48i64 {
            let at = fmt(now - Duration::hours(n));
            let milli = 8_000 + st * 1_500 + (n * 53 % 400) * 11;
            let v = format!("{}.{:03}", milli / 1000, milli % 1000);
            let meta = format!("{{\"q\":{},\"seq\":{n}}}", 1 + (n + st) % 3);
            sqlx::query("INSERT INTO samples (id, station_id, metric, value, taken_at, meta) VALUES (?,?,?,?,?,?)")
                .bind(id).bind(st).bind("pm25").bind(v).bind(at).bind(meta)
                .execute(&mut *tx).await?;
            id += 1;
        }
    }
    tx.commit().await?;
    Ok(())
}
