//! Logistics seed over raw sqlx. Eight locations, eleven legs (one cycle: FRA, VIE, BUD, ZAG, FRA),
//! twelve shipments and five events. Timestamps `YYYY-MM-DD HH:MM:SS.ffffff`.

#[path = "../seedvary.rs"]
mod seedvary;

use sqlx::{Connection, SqliteConnection};

pub const NOW: &str = "2025-01-01 00:30:00.000000";

const LOCATIONS: &[(i64, &str, &str, &str, &str)] = &[
    (1, "AMS", "Amsterdam", "52.370200", "4.895200"),
    (2, "FRA", "Frankfurt", "50.110900", "8.682100"),
    (3, "PAR", "Paris", "48.856600", "2.352200"),
    (4, "MUC", "Munich", "48.135100", "11.582000"),
    (5, "VIE", "Vienna", "48.208200", "16.373800"),
    (6, "BUD", "Budapest", "47.497900", "19.040200"),
    (7, "ZAG", "Zagreb", "45.815000", "15.981900"),
    (8, "MAD", "Madrid", "40.416800", "-3.703800"),
];

/// (from, to, mode, hours, km)
const LEGS: &[(i64, i64, &str, i32, i32)] = &[
    (1, 2, "road", 6, 440),
    (1, 3, "road", 5, 500),
    (2, 4, "rail", 4, 390),
    (3, 4, "road", 9, 830),
    (2, 5, "air", 2, 640),
    (4, 5, "rail", 3, 360),
    (5, 6, "rail", 3, 245),
    (4, 6, "road", 8, 700),
    (6, 7, "road", 5, 350),
    (7, 2, "road", 11, 880),
    (3, 8, "air", 3, 1050),
];

/// (tracking, origin, destination, status, weight)
const SHIPMENTS: &[(&str, i64, i64, &str, &str)] = &[
    ("LG-0001", 1, 6, "created", "12.50"),
    ("LG-0002", 1, 4, "created", "3.20"),
    ("LG-0003", 3, 5, "created", "48.00"),
    ("LG-0004", 2, 6, "created", "4.75"),
    ("LG-0005", 1, 5, "picked_up", "7.00"),
    ("LG-0006", 3, 8, "picked_up", "120.40"),
    ("LG-0007", 4, 6, "picked_up", "0.80"),
    ("LG-0008", 1, 7, "in_transit", "25.00"),
    ("LG-0009", 2, 6, "in_transit", "9.99"),
    ("LG-0010", 3, 4, "in_transit", "60.00"),
    ("LG-0011", 1, 3, "delivered", "5.50"),
    ("LG-0012", 4, 5, "delivered", "15.25"),
];

pub async fn seed(url: &str, _scale: u32, _seed: u64) -> Result<(), sqlx::Error> {
    seed_base(url, _scale, _seed).await?;
    seedvary::vary(url).await
}

async fn seed_base(url: &str, _scale: u32, _seed: u64) -> Result<(), sqlx::Error> {
    let mut c = SqliteConnection::connect(url).await?;
    sqlx::query("PRAGMA foreign_keys = ON")
        .execute(&mut c)
        .await?;
    let mut tx = c.begin().await?;
    for (id, code, name, lat, lng) in LOCATIONS {
        sqlx::query("INSERT INTO locations (id, code, name, lat, lng, created_at, updated_at) VALUES (?,?,?,?,?,?,?)")
            .bind(id).bind(code).bind(name).bind(lat).bind(lng).bind(NOW).bind(NOW)
            .execute(&mut *tx).await?;
    }
    for (i, (from, to, mode, hours, km)) in LEGS.iter().enumerate() {
        sqlx::query("INSERT INTO legs (id, from_id, to_id, mode, hours, km) VALUES (?,?,?,?,?,?)")
            .bind(i as i64 + 1)
            .bind(from)
            .bind(to)
            .bind(mode)
            .bind(hours)
            .bind(km)
            .execute(&mut *tx)
            .await?;
    }
    for (i, (tracking, o, d, status, w)) in SHIPMENTS.iter().enumerate() {
        sqlx::query("INSERT INTO shipments (id, tracking, origin_id, destination_id, status, weight_kg, lock_version, deleted_at, created_at, updated_at) VALUES (?,?,?,?,?,?,0,NULL,?,?)")
            .bind(i as i64 + 1).bind(tracking).bind(o).bind(d).bind(status).bind(w).bind(NOW).bind(NOW)
            .execute(&mut *tx).await?;
    }
    let events: &[(&str, i64, &str, Option<&str>)] = &[
        ("Shipment", 1, "created", None),
        ("Shipment", 5, "picked_up", Some("dock 3")),
        ("Shipment", 8, "scan", Some("hub MUC")),
        ("Location", 4, "closure", Some("storm")),
        ("Location", 4, "reopened", None),
    ];
    for (i, (ty, id, kind, note)) in events.iter().enumerate() {
        sqlx::query("INSERT INTO events (id, subject_type, subject_id, kind, note, occurred_at, created_at) VALUES (?,?,?,?,?,?,?)")
            .bind(i as i64 + 1).bind(ty).bind(id).bind(kind).bind(note).bind(NOW).bind(NOW)
            .execute(&mut *tx).await?;
    }
    tx.commit().await?;
    Ok(())
}
