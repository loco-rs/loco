//! STI seed over raw sqlx: five vehicles.

#[path = "../seedvary.rs"]
mod seedvary;

use sqlx::{Connection, SqliteConnection};

pub async fn seed(url: &str) -> Result<(), sqlx::Error> {
    seed_base(url).await?;
    seedvary::vary(url).await
}

async fn seed_base(url: &str) -> Result<(), sqlx::Error> {
    let mut c = SqliteConnection::connect(url).await?;
    let mut tx = c.begin().await?;
    // (id, type, name, doors, payload, speed)
    for (id, ty, name, doors, payload, speed) in [
        (
            1i64,
            None::<&str>,
            "plain",
            None::<i64>,
            None::<i64>,
            None::<i64>,
        ),
        (2, Some("Car"), "sedan", Some(4), None, Some(120)),
        (3, Some("SportsCar"), "racer", Some(2), None, Some(250)),
        (4, Some("Lorry"), "hauler", None, Some(9000), Some(90)),
        (5, Some("Car"), "mini", Some(3), None, Some(100)),
    ] {
        sqlx::query(
            "INSERT INTO vehicles (id, type, name, doors, payload, speed) VALUES (?,?,?,?,?,?)",
        )
        .bind(id)
        .bind(ty)
        .bind(name)
        .bind(doors)
        .bind(payload)
        .bind(speed)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(())
}
