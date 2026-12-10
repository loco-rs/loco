//! Deterministic hand-written seed over raw sqlx (CONVENTIONS section 1). NOW is 2026-03-01 12:00:00Z.
//! Owner 1 `rich` has one of everything and two tasks with two steps each; owner 2 `plain` has a profile only.

use sqlx::{Connection, SqliteConnection};

pub const NOW_SECS: i64 = 1_772_366_400; // 2026-03-01T12:00:00Z

pub async fn seed(url: &str) -> Result<(), sqlx::Error> {
    let mut c = SqliteConnection::connect(url).await?;
    let mut tx = c.begin().await?;
    for sql in [
        "INSERT INTO owners (name) VALUES ('rich'), ('plain'), ('guarded')",
        "INSERT INTO profiles (owner_id, name) VALUES (1, 'p1'), (2, 'p2')",
        "INSERT INTO badges (owner_id, name) VALUES (1, 'b1')",
        "INSERT INTO rings (owner_id, name) VALUES (1, 'r1')",
        "INSERT INTO tasks (owner_id, name) VALUES (1, 't1'), (1, 't2'), (3, 'halt')",
        "INSERT INTO steps (task_id, name) VALUES (1, 's1'), (1, 's2'), (2, 's3'), (2, 's4'), (3, 's5')",
        "INSERT INTO groups (name) VALUES ('g1'), ('g2')",
        "INSERT INTO memberships (owner_id, group_id) VALUES (1, 1), (1, 2)",
        "INSERT INTO posts (title) VALUES ('post1'), ('post2')",
        "INSERT INTO comments (post_id, body) VALUES (1, 'c1'), (2, 'c2')",
    ] {
        sqlx::query(sql).execute(&mut *tx).await?;
    }
    tx.commit().await
}
