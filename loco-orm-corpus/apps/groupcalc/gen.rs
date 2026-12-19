//! Deterministic hand-written seed over raw sqlx: 3 reps, 8 customers, 30 orders, 1 to 3 items an order.

#[path = "../seedvary.rs"]
mod seedvary;

use sqlx::{Connection, SqliteConnection};

pub const NOW_SECS: i64 = 1_772_366_400; // 2026-03-01T12:00:00Z

const STATUSES: [&str; 3] = ["open", "paid", "void"];
const CHANNELS: [&str; 2] = ["web", "shop"];
const TIERS: [&str; 2] = ["gold", "basic"];

pub async fn seed(url: &str) -> Result<(), sqlx::Error> {
    seed_base(url).await?;
    seedvary::vary(url).await
}

async fn seed_base(url: &str) -> Result<(), sqlx::Error> {
    let mut c = SqliteConnection::connect(url).await?;
    let mut tx = c.begin().await?;
    for (id, name) in [(1, "ann"), (2, "bo"), (3, "cy")] {
        sqlx::query("INSERT INTO reps (id, name) VALUES (?, ?)")
            .bind(id)
            .bind(name)
            .execute(&mut *tx)
            .await?;
    }
    for id in 1..=8i64 {
        sqlx::query("INSERT INTO customers (id, rep_id, name, tier) VALUES (?, ?, ?, ?)")
            .bind(id)
            .bind((id - 1) % 3 + 1)
            .bind(format!("customer-{id}"))
            .bind(TIERS[(id % 2) as usize])
            .execute(&mut *tx)
            .await?;
    }
    for id in 1..=30i64 {
        let customer = (id * 5) % 8 + 1;
        let status = STATUSES[(id % 3) as usize];
        let channel = CHANNELS[((id / 2) % 2) as usize];
        let cents = 1000 + (id * 7919) % 9000;
        sqlx::query(
            "INSERT INTO orders (id, customer_id, status, channel, amount_cents, qty) VALUES (?, ?, ?, ?, ?, ?)",
        )
        .bind(id)
        .bind(customer)
        .bind(status)
        .bind(channel)
        .bind(cents)
        .bind(id % 4 + 1)
        .execute(&mut *tx)
        .await?;
        for k in 0..(id % 3 + 1) {
            sqlx::query("INSERT INTO items (order_id, sku) VALUES (?, ?)")
                .bind(id)
                .bind(format!("sku-{}", (id + k) % 5))
                .execute(&mut *tx)
                .await?;
        }
    }
    tx.commit().await?;
    Ok(())
}
