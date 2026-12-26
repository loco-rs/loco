//! Telemetry seed over raw sqlx. Five devices; 144 readings (every 10 minutes for 24 hours) for
//! devices 1 to 3, two metrics each alternating. Timestamps `YYYY-MM-DD HH:MM:SS.ffffff`.

#[path = "../seedvary.rs"]
mod seedvary;

use chrono::{Duration, NaiveDateTime};
use sqlx::{Connection, SqliteConnection};

pub const NOW: &str = "2025-01-01 00:30:00";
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

/// (id, serial, name, kind, firmware, online)
type DeviceRow = (
    i64,
    &'static str,
    &'static str,
    &'static str,
    Option<&'static str>,
    bool,
);
const DEVICES: &[DeviceRow] = &[
    (1, "T-0001", "Lobby", "thermostat", Some("1.0.2"), true),
    (
        2,
        "T-0002",
        "Boiler room",
        "thermostat",
        Some("1.0.2"),
        true,
    ),
    (3, "M-0001", "Main meter", "meter", None, true),
    (4, "C-0001", "Gate camera", "camera", Some("2.1.0"), false),
    (5, "M-0002", "Spare meter", "meter", None, false),
];

pub async fn seed(url: &str, _scale: u32, _seed: u64) -> Result<(), sqlx::Error> {
    seed_base(url, _scale, _seed).await?;
    seedvary::vary_tables(url, &["devices"]).await
}

async fn seed_base(url: &str, _scale: u32, _seed: u64) -> Result<(), sqlx::Error> {
    let mut c = SqliteConnection::connect(url).await?;
    sqlx::query("PRAGMA foreign_keys = ON")
        .execute(&mut c)
        .await?;
    let mut tx = c.begin().await?;
    for (id, serial, name, kind, fw, online) in DEVICES {
        sqlx::query("INSERT INTO devices (id, serial, name, kind, firmware, online, created_at, updated_at) VALUES (?,?,?,?,?,?,?,?)")
            .bind(id).bind(serial).bind(name).bind(kind).bind(fw).bind(online).bind(NOW).bind(NOW)
            .execute(&mut *tx).await?;
    }
    let now = ts(NOW);
    let mut id = 1i64;
    for dev in 1..=3i64 {
        for n in 0..144i64 {
            let at = fmt(now - Duration::minutes(10 * n));
            let (metric, base) = if n % 2 == 0 {
                ("temp", 18_000)
            } else {
                ("humidity", 40_000)
            };
            let milli = base + dev * 1_000 + (n * 37 % 500) * 7;
            let unit = if metric == "temp" { "C" } else { "%" };
            let payload = format!(
                "{{\"unit\":\"{unit}\",\"battery\":{},\"seq\":{n}}}",
                100 - n / 4
            );
            let v = format!("{}.{:03}", milli / 1000, milli % 1000);
            sqlx::query("INSERT INTO readings (id, device_id, metric, value, recorded_at, payload, created_at) VALUES (?,?,?,?,?,?,?)")
                .bind(id).bind(dev).bind(metric).bind(v).bind(&at).bind(payload).bind(NOW)
                .execute(&mut *tx).await?;
            id += 1;
        }
    }
    tx.commit().await?;
    Ok(())
}
