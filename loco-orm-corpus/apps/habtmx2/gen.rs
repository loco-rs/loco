//! Habtmx2 seed over raw sqlx: four writers, four works, the links (one pair twice).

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
    for (id, name) in [(1i64, "Ann"), (2, "Bo"), (3, "Cy"), (4, "Di")] {
        sqlx::query("INSERT INTO writers (id, name) VALUES (?,?)")
            .bind(id)
            .bind(name)
            .execute(&mut *tx)
            .await?;
    }
    for (id, title, p) in [
        (1i64, "W1", true),
        (2, "W2", false),
        (3, "W3", true),
        (4, "W4", true),
    ] {
        sqlx::query("INSERT INTO works (id, title, published) VALUES (?,?,?)")
            .bind(id)
            .bind(title)
            .bind(p)
            .execute(&mut *tx)
            .await?;
    }
    for (w, k) in [(1i64, 1i64), (1, 2), (2, 1), (2, 3), (3, 3), (3, 3)] {
        sqlx::query("INSERT INTO authorships (writer_id, work_id) VALUES (?,?)")
            .bind(w)
            .bind(k)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await
}
