//! Deterministic listings seed over raw sqlx (CONVENTIONS section 1). Fixed data, no randomness.

#[path = "../seedvary.rs"]
mod seedvary;

use sqlx::{Connection, SqliteConnection};

pub const NOW: &str = "2026-04-01 12:00:00.000000";

/// (id, name)
const AGENTS: &[(i64, &str)] = &[(1, "ana"), (2, "ben"), (3, "caro")];

/// (id, agent, title, city, kind, beds, price in cents, lat, lon, status)
type ListingRow = (
    i64,
    i64,
    &'static str,
    &'static str,
    &'static str,
    i32,
    i64,
    f64,
    f64,
    &'static str,
);
const LISTINGS: &[ListingRow] = &[
    (
        1,
        1,
        "Harbour Loft",
        "Lisbon",
        "apartment",
        2,
        45_000_000,
        38.7060,
        -9.1450,
        "active",
    ),
    (
        2,
        1,
        "Alfama Flat",
        "Lisbon",
        "apartment",
        1,
        28_000_000,
        38.7110,
        -9.1290,
        "active",
    ),
    (
        3,
        2,
        "Belem House",
        "Lisbon",
        "house",
        4,
        98_000_000,
        38.6970,
        -9.2060,
        "active",
    ),
    (
        4,
        2,
        "Gracia Studio",
        "Barcelona",
        "apartment",
        0,
        21_000_000,
        41.4030,
        2.1560,
        "active",
    ),
    (
        5,
        2,
        "Eixample 3BR",
        "Barcelona",
        "apartment",
        3,
        61_000_000,
        41.3920,
        2.1640,
        "active",
    ),
    (
        6,
        3,
        "Sitges Villa",
        "Barcelona",
        "house",
        5,
        145_000_000,
        41.2370,
        1.8050,
        "sold",
    ),
    (
        7,
        3,
        "Porto Ribeira",
        "Porto",
        "apartment",
        2,
        32_000_000,
        41.1400,
        -8.6110,
        "active",
    ),
    (
        8,
        3,
        "Foz Duplex",
        "Porto",
        "house",
        3,
        52_000_000,
        41.1500,
        -8.6770,
        "active",
    ),
    (
        9,
        1,
        "Mouraria Room",
        "Lisbon",
        "apartment",
        1,
        19_000_000,
        38.7160,
        -9.1350,
        "withdrawn",
    ),
    (
        10,
        3,
        "Boavista Flat",
        "Porto",
        "apartment",
        2,
        30_500_000,
        41.1580,
        -8.6290,
        "active",
    ),
];

/// (id, listing, price, changed_at)
const HISTORY: &[(i64, i64, i64, &str)] = &[
    (1, 1, 48_000_000, "2026-01-10 09:00:00.000000"),
    (2, 1, 46_500_000, "2026-02-10 09:00:00.000000"),
    (3, 1, 45_000_000, "2026-03-10 09:00:00.000000"),
    (4, 2, 27_000_000, "2026-01-15 09:00:00.000000"),
    (5, 2, 28_000_000, "2026-03-01 09:00:00.000000"),
    (6, 3, 98_000_000, "2026-02-01 09:00:00.000000"),
    (7, 5, 64_000_000, "2026-02-05 09:00:00.000000"),
    (8, 5, 61_000_000, "2026-03-05 09:00:00.000000"),
    (9, 7, 32_000_000, "2026-02-20 09:00:00.000000"),
    (10, 8, 55_000_000, "2026-01-20 09:00:00.000000"),
    (11, 8, 52_000_000, "2026-03-20 09:00:00.000000"),
];

/// (id, owner, name, criteria)
const SEARCHES: &[(i64, &str, &str, &str)] = &[
    (
        1,
        "ines",
        "lisbon-cheap",
        r#"{"city":"Lisbon","max_price":30000000,"min_beds":1}"#,
    ),
    (2, "ines", "any-house", r#"{"kind":"house"}"#),
    (
        3,
        "joao",
        "porto-2bed",
        r#"{"city":"Porto","min_beds":2,"tags":["balcony","lift"]}"#,
    ),
    (
        4,
        "kim",
        "barcelona",
        r#"{"city":"Barcelona","max_price":70000000}"#,
    ),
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
    for (id, name) in AGENTS {
        sqlx::query("INSERT INTO agents (id, name) VALUES (?, ?)")
            .bind(id)
            .bind(name)
            .execute(&mut *tx)
            .await?;
    }
    for (id, agent, title, city, kind, beds, price, lat, lon, status) in LISTINGS {
        sqlx::query("INSERT INTO listings (id, agent_id, title, city, kind, beds, price_cents, lat, lon, status, listed_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)")
            .bind(id).bind(agent).bind(title).bind(city).bind(kind).bind(beds).bind(price)
            .bind(lat).bind(lon).bind(status).bind(NOW)
            .execute(&mut *tx)
            .await?;
    }
    for (id, listing, price, at) in HISTORY {
        sqlx::query("INSERT INTO price_history (id, listing_id, price_cents, changed_at) VALUES (?, ?, ?, ?)")
            .bind(id).bind(listing).bind(price).bind(at)
            .execute(&mut *tx)
            .await?;
    }
    for (id, owner, name, criteria) in SEARCHES {
        sqlx::query("INSERT INTO saved_searches (id, owner, name, criteria, created_at) VALUES (?, ?, ?, ?, ?)")
            .bind(id).bind(owner).bind(name).bind(criteria).bind(NOW)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(())
}
