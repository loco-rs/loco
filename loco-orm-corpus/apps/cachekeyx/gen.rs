//! Cachekeyx seed over raw sqlx: two shops, five notes with distinct stamps (one has no `updated_at`).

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
    for (id, name) in [(1i64, "north"), (2, "south")] {
        sqlx::query("INSERT INTO shops (id, name) VALUES (?,?)")
            .bind(id)
            .bind(name)
            .execute(&mut *tx)
            .await?;
    }
    // (id, shop, title, created_at, updated_at, edited_at)
    type NoteRow = (
        i64,
        i64,
        &'static str,
        &'static str,
        Option<&'static str>,
        Option<&'static str>,
    );
    let notes: [NoteRow; 5] = [
        (
            1,
            1,
            "alpha",
            "2026-01-08 12:34:56.123456",
            Some("2026-01-08 12:34:56.123456"),
            Some("2026-01-08 12:34:56.123456"),
        ),
        (
            2,
            1,
            "beta",
            "2026-01-09 00:00:01.000001",
            Some("2026-02-01 08:00:00.500000"),
            Some("2026-02-02 08:00:00"),
        ),
        (
            3,
            2,
            "gamma",
            "2026-01-10 10:10:10",
            Some("2026-01-10 10:10:10"),
            None,
        ),
        (
            4,
            2,
            "delta",
            "2026-01-11 23:59:59.999999",
            Some("2026-03-05 01:02:03.040506"),
            Some("2026-03-04 00:00:00"),
        ),
        (5, 1, "epsilon", "2026-01-12 06:00:00", None, None),
    ];
    for (id, shop, title, created, updated, edited) in notes {
        sqlx::query("INSERT INTO notes (id, shop_id, title, created_at, updated_at, edited_at) VALUES (?,?,?,?,?,?)")
            .bind(id).bind(shop).bind(title).bind(created).bind(updated).bind(edited).execute(&mut *tx).await?;
    }
    tx.commit().await?;
    Ok(())
}
