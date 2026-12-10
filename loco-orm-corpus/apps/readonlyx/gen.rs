//! Readonlyx seed over raw sqlx: two owners, three gadgets. Rows stamped `OLD`.

use sqlx::{Connection, SqliteConnection};

pub const OLD: &str = "2026-12-01 09:00:00.000000";

pub async fn seed(url: &str) -> Result<(), sqlx::Error> {
    let mut c = SqliteConnection::connect(url).await?;
    let mut tx = c.begin().await?;
    for (id, name) in [(1i64, "ann"), (2, "bob")] {
        sqlx::query("INSERT INTO owners (id, name) VALUES (?,?)")
            .bind(id)
            .bind(name)
            .execute(&mut *tx)
            .await?;
    }
    for (id, name, ship, qty, owner) in [
        (1i64, "g1", "Pearl", 1i64, 1i64),
        (2, "g2", "Revenge", 2, 1),
        (3, "g3", "Pearl", 3, 2),
    ] {
        sqlx::query("INSERT INTO gadgets (id, owner_id, name, ship, qty, created_at, updated_at) VALUES (?,?,?,?,?,?,?)")
            .bind(id).bind(owner).bind(name).bind(ship).bind(qty).bind(OLD).bind(OLD).execute(&mut *tx).await?;
    }
    tx.commit().await?;
    Ok(())
}
