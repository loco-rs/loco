//! Deterministic seed over raw sqlx (CONVENTIONS section 1).

#[path = "../seedvary.rs"]
mod seedvary;

use sqlx::{Connection, SqliteConnection};

pub async fn seed(url: &str) -> Result<(), sqlx::Error> {
    seed_base(url).await?;
    seedvary::vary_tables(
        url,
        &[
            "articles", "videos", "photos", "messages", "notices", "comments", "entries",
        ],
    )
    .await
}

async fn seed_base(url: &str) -> Result<(), sqlx::Error> {
    let mut conn = SqliteConnection::connect(url).await?;
    let mut tx = conn.begin().await?;
    for (sql, rows) in [
        (
            "INSERT INTO articles (id, title) VALUES (?,?)",
            &[(1, "A1"), (2, "A2")][..],
        ),
        (
            "INSERT INTO videos (id, title) VALUES (?,?)",
            &[(1, "V1")][..],
        ),
        (
            "INSERT INTO photos (id, title) VALUES (?,?)",
            &[(1, "P1")][..],
        ),
        (
            "INSERT INTO messages (id, body) VALUES (?,?)",
            &[(1, "hello"), (2, "again")][..],
        ),
        (
            "INSERT INTO notices (id, body) VALUES (?,?)",
            &[(1, "maintenance")][..],
        ),
    ] {
        for (id, text) in rows {
            sqlx::query(sql)
                .bind(id)
                .bind(text)
                .execute(&mut *tx)
                .await?;
        }
    }
    for (id, body, sid, st) in [
        (1, "c1", 1, "Article"),
        (2, "c2", 1, "Article"),
        (3, "c3", 1, "Video"),
        (4, "c4", 1, "Pic"),
        (5, "c5", 2, "Article"),
    ] {
        sqlx::query("INSERT INTO comments (id, body, subject_id, subject_type) VALUES (?,?,?,?)")
            .bind(id)
            .bind(body)
            .bind(sid)
            .bind(st)
            .execute(&mut *tx)
            .await?;
    }
    for (id, label, hid, kind) in [(1, "gold", 1, "Article"), (2, "silver", 1, "Video")] {
        sqlx::query("INSERT INTO badges (id, label, holder_id, holder_kind) VALUES (?,?,?,?)")
            .bind(id)
            .bind(label)
            .bind(hid)
            .bind(kind)
            .execute(&mut *tx)
            .await?;
    }
    for (id, eid, et) in [(1, 1, "Message"), (2, 1, "Notice"), (3, 2, "Message")] {
        sqlx::query("INSERT INTO entries (id, entryable_id, entryable_type) VALUES (?,?,?)")
            .bind(id)
            .bind(eid)
            .bind(et)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(())
}
