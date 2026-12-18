//! Deterministic fleet seed over raw sqlx (CONVENTIONS section 1). Fixed data, no randomness.
//! Only the portable tables are seeded; the PostgreSQL-only tables are filled by the steps.

#[path = "../seedvary.rs"]
mod seedvary;

use sqlx::{Connection, SqliteConnection};

pub const NOW: &str = "2026-04-01 12:00:00.000000";

/// (id, name, tier)
const CUSTOMERS: &[(i64, &str, &str)] = &[
    (1, "ines", "gold"),
    (2, "joao", "standard"),
    (3, "kim", "standard"),
    (4, "lena", "gold"),
];

/// (id, plate, model, category, seats, daily price in cents, status, specs)
type VehicleRow = (
    i64,
    &'static str,
    &'static str,
    &'static str,
    i32,
    i64,
    &'static str,
    &'static str,
);
const VEHICLES: &[VehicleRow] = &[
    (
        1,
        "AA-01-AA",
        "Fiat 500",
        "compact",
        4,
        4_500,
        "active",
        r#"{"fuel":"petrol","range_km":450,"features":["bluetooth"]}"#,
    ),
    (
        2,
        "AA-02-BB",
        "VW Polo",
        "compact",
        5,
        5_200,
        "active",
        r#"{"fuel":"petrol","range_km":520,"features":["bluetooth","cruise"]}"#,
    ),
    (
        3,
        "BB-03-CC",
        "Renault Zoe",
        "ev",
        5,
        6_800,
        "active",
        r#"{"fuel":"electric","range_km":300,"features":["bluetooth","charger"]}"#,
    ),
    (
        4,
        "BB-04-DD",
        "Tesla 3",
        "ev",
        5,
        11_000,
        "active",
        r#"{"fuel":"electric","range_km":560,"features":["autopilot","charger"]}"#,
    ),
    (
        5,
        "CC-05-EE",
        "Toyota RAV4",
        "suv",
        5,
        8_900,
        "active",
        r#"{"fuel":"hybrid","range_km":800,"features":["towbar","cruise"]}"#,
    ),
    (
        6,
        "CC-06-FF",
        "Skoda Kodiaq",
        "suv",
        7,
        9_400,
        "maintenance",
        r#"{"fuel":"diesel","range_km":900,"features":["towbar"]}"#,
    ),
    (
        7,
        "DD-07-GG",
        "Ford Transit",
        "van",
        9,
        12_500,
        "active",
        r#"{"fuel":"diesel","range_km":700,"features":["towbar","ramp"]}"#,
    ),
    (
        8,
        "DD-08-HH",
        "Mercedes Vito",
        "van",
        8,
        13_900,
        "active",
        r#"{"fuel":"diesel","range_km":750,"features":["cruise","ramp"]}"#,
    ),
    (
        9,
        "EE-09-II",
        "Opel Corsa",
        "compact",
        5,
        3_900,
        "retired",
        r#"{"fuel":"petrol","range_km":410,"features":[]}"#,
    ),
    (
        10,
        "EE-10-JJ",
        "Nissan Leaf",
        "ev",
        5,
        6_200,
        "active",
        r#"{"fuel":"electric","range_km":270,"features":["charger"]}"#,
    ),
];

/// (id, vehicle, customer, starts_at, ends_at, status, total in cents)
const RESERVATIONS: &[(i64, i64, i64, &str, &str, &str, i64)] = &[
    (
        1,
        1,
        1,
        "2026-04-10 09:00:00.000000",
        "2026-04-13 09:00:00.000000",
        "confirmed",
        13_500,
    ),
    (
        2,
        1,
        2,
        "2026-04-20 09:00:00.000000",
        "2026-04-22 09:00:00.000000",
        "held",
        9_000,
    ),
    (
        3,
        5,
        4,
        "2026-04-12 10:00:00.000000",
        "2026-04-19 10:00:00.000000",
        "confirmed",
        62_300,
    ),
    (
        4,
        7,
        3,
        "2026-04-05 08:00:00.000000",
        "2026-04-06 08:00:00.000000",
        "cancelled",
        12_500,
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
    for (id, name, tier) in CUSTOMERS {
        sqlx::query("INSERT INTO customers (id, name, tier) VALUES (?, ?, ?)")
            .bind(id)
            .bind(name)
            .bind(tier)
            .execute(&mut *tx)
            .await?;
    }
    for (id, plate, model, category, seats, daily, status, specs) in VEHICLES {
        sqlx::query("INSERT INTO vehicles (id, plate, model, category, seats, daily_cents, status, specs, created_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)")
            .bind(id).bind(plate).bind(model).bind(category).bind(seats).bind(daily).bind(status)
            .bind(specs).bind(NOW)
            .execute(&mut *tx)
            .await?;
    }
    for (id, vehicle, customer, from, to, status, total) in RESERVATIONS {
        sqlx::query("INSERT INTO reservations (id, vehicle_id, customer_id, starts_at, ends_at, status, total_cents) VALUES (?, ?, ?, ?, ?, ?, ?)")
            .bind(id).bind(vehicle).bind(customer).bind(from).bind(to).bind(status).bind(total)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(())
}
