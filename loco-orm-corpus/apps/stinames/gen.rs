//! Stinames seed over raw sqlx: two owners and seven vehicles whose `kind` holds the stored STI names:
//! a base row (NULL), full class names (`Fleet::Car`), an overridden `sti_name` (`Sports`), a legacy name a
//! `find_sti_class` override maps (`Legacy`), and a demodulized one (`Boat`).

#[path = "../seedvary.rs"]
mod seedvary;

use sqlx::{Connection, SqliteConnection};

const OWNERS: &[(i64, &str)] = &[(1, "Ann"), (2, "Bob")];
type VehicleRow = (i64, Option<&'static str>, &'static str, i64, Option<i64>);
/// (id, kind, name, wheels, owner)
const VEHICLES: &[VehicleRow] = &[
    (1, None, "bike", 2, Some(1)),
    (2, Some("Fleet::Car"), "sedan", 4, Some(1)),
    (3, Some("Fleet::Truck"), "hauler", 6, Some(2)),
    (4, Some("Sports"), "racer", 4, Some(1)),
    (5, Some("Legacy"), "oldcar", 4, Some(2)),
    (6, Some("Fleet::Car"), "coupe", 4, Some(2)),
    (7, Some("Boat"), "dinghy", 0, None),
];

pub async fn seed(url: &str, _scale: u32, _seed: u64) -> Result<(), sqlx::Error> {
    seed_base(url, _scale, _seed).await?;
    seedvary::vary(url).await
}

async fn seed_base(url: &str, _scale: u32, _seed: u64) -> Result<(), sqlx::Error> {
    let mut c = SqliteConnection::connect(url).await?;
    let mut tx = c.begin().await?;
    for (id, name) in OWNERS {
        sqlx::query("INSERT INTO owners (id, name) VALUES (?,?)")
            .bind(id)
            .bind(name)
            .execute(&mut *tx)
            .await?;
    }
    for (id, kind, name, wheels, owner) in VEHICLES {
        sqlx::query("INSERT INTO vehicles (id, kind, name, wheels, owner_id) VALUES (?,?,?,?,?)")
            .bind(id)
            .bind(kind)
            .bind(name)
            .bind(wheels)
            .bind(owner)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(())
}
