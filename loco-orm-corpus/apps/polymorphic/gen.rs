//! Deterministic seed over raw sqlx (CONVENTIONS section 1).

use sqlx::{Connection, SqliteConnection};

pub const NOW_SECS: i64 = 1_772_366_400; // 2026-03-01T12:00:00Z

pub async fn seed(url: &str) -> Result<(), sqlx::Error> {
    let mut conn = SqliteConnection::connect(url).await?;
    let mut tx = conn.begin().await?;
    for (table, col, rows) in [
        ("articles", "title", &[(1, "A1"), (2, "A2")][..]),
        ("videos", "title", &[(1, "V1")][..]),
        ("photos", "title", &[(1, "P1")][..]),
        ("messages", "body", &[(1, "hello"), (2, "again")][..]),
        ("notices", "body", &[(1, "maintenance")][..]),
    ] {
        for (id, text) in rows {
            sqlx::query(&format!("INSERT INTO {table} (id, {col}) VALUES (?,?)"))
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
