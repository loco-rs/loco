//! Deterministic seed over raw sqlx (CONVENTIONS section 1).

#[path = "../seedvary.rs"]
mod seedvary;

use sqlx::{Connection, SqliteConnection};

pub const NOW_SECS: i64 = 1_772_366_400; // 2026-03-01T12:00:00Z

const KEEPERS: &[(i64, &str)] = &[(1, "kai"), (2, "lou"), (3, "mo")];
/// (id, kind, name, keeper)
const ANIMALS: &[(i64, Option<&str>, &str, Option<i64>)] = &[
    (1, Some("Dog"), "rex", Some(1)),
    (2, Some("Puppy"), "pip", Some(1)),
    (3, Some("Cat"), "tom", Some(1)),
    (4, Some("Dog"), "ace", Some(2)),
    (5, Some("Cat"), "kit", Some(2)),
    (6, None, "plain", None),
];
/// (id, dog, label)
const BONES: &[(i64, i64, &str)] = &[
    (1, 1, "femur"),
    (2, 1, "rib"),
    (3, 2, "chip"),
    (4, 4, "knuckle"),
];
/// (id, name, owner type, owner id): the owner type is the STI base class, as Rails stores it.
const TOYS: &[(i64, &str, &str, i64)] = &[
    (1, "ball", "Animal", 1),
    (2, "yarn", "Animal", 3),
    (3, "rope", "Animal", 2),
];

pub async fn seed(url: &str) -> Result<(), sqlx::Error> {
    seed_base(url).await?;
    seedvary::vary_tables(url, &["keepers", "animals", "toys"]).await
}

async fn seed_base(url: &str) -> Result<(), sqlx::Error> {
    let mut c = SqliteConnection::connect(url).await?;
    sqlx::query("PRAGMA foreign_keys = ON")
        .execute(&mut c)
        .await?;
    let mut tx = c.begin().await?;
    for (id, name) in KEEPERS {
        sqlx::query("INSERT INTO keepers (id, name) VALUES (?, ?)")
            .bind(id)
            .bind(name)
            .execute(&mut *tx)
            .await?;
    }
    for (id, kind, name, keeper) in ANIMALS {
        sqlx::query("INSERT INTO animals (id, kind, name, keeper_id) VALUES (?, ?, ?, ?)")
            .bind(id)
            .bind(kind)
            .bind(name)
            .bind(keeper)
            .execute(&mut *tx)
            .await?;
    }
    for (id, dog, label) in BONES {
        sqlx::query("INSERT INTO bones (id, dog_id, label) VALUES (?, ?, ?)")
            .bind(id)
            .bind(dog)
            .bind(label)
            .execute(&mut *tx)
            .await?;
    }
    for (id, name, ty, owner) in TOYS {
        sqlx::query("INSERT INTO toys (id, name, owner_type, owner_id) VALUES (?, ?, ?, ?)")
            .bind(id)
            .bind(name)
            .bind(ty)
            .bind(owner)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(())
}
