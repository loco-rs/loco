//! Reporting seed over raw sqlx: 12 customers, orders and items from fixed formulas (no randomness).
//! Customers 6 and 12 have no orders.

#[path = "../seedvary.rs"]
mod seedvary;

use sqlx::{Connection, SqliteConnection};

const REGIONS: [&str; 4] = ["north", "south", "east", "west"];
const STATUS: [&str; 4] = ["open", "paid", "shipped", "void"];
const SKUS: [&str; 5] = ["A1", "B2", "C3", "D4", "E5"];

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
    for i in 1..=12i64 {
        sqlx::query("INSERT INTO customers (id, name, region, tier) VALUES (?,?,?,?)")
            .bind(i)
            .bind(format!("C{i:02}"))
            .bind(REGIONS[(i as usize - 1) % 4])
            .bind((i * 7) % 3)
            .execute(&mut *tx)
            .await?;
    }
    let (mut oid, mut iid) = (0i64, 0i64);
    for cust in 1..=12i64 {
        for k in 0..((cust * 5) % 6) {
            oid += 1;
            let mut items = vec![];
            for j in 0..(1 + oid % 3) {
                iid += 1;
                let qty = 1 + (oid * (j + 1)) % 4;
                let price = 10 * (1 + (oid + j) % 7);
                items.push((iid, SKUS[((oid + j) % 5) as usize], qty, price));
            }
            let total: i64 = items.iter().map(|i| i.2 * i.3).sum();
            sqlx::query(
                "INSERT INTO orders (id, customer_id, status, total, day) VALUES (?,?,?,?,?)",
            )
            .bind(oid)
            .bind(cust)
            .bind(STATUS[((cust + k) % 4) as usize])
            .bind(total)
            .bind(1 + (oid * 3) % 28)
            .execute(&mut *tx)
            .await?;
            for (id, sku, qty, price) in items {
                sqlx::query(
                    "INSERT INTO order_items (id, order_id, sku, qty, price) VALUES (?,?,?,?,?)",
                )
                .bind(id)
                .bind(oid)
                .bind(sku)
                .bind(qty)
                .bind(price)
                .execute(&mut *tx)
                .await?;
            }
        }
    }
    tx.commit().await?;
    Ok(())
}
