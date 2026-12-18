//! Timekeeper seed over raw sqlx: one project, two tasks, three events. Rows are stamped `OLD`.

#[path = "../seedvary.rs"]
mod seedvary;

use sqlx::{Connection, SqliteConnection};

pub const OLD: &str = "2026-12-01 09:00:00.000000";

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
    sqlx::query("INSERT INTO projects (id, name, created_at, updated_at) VALUES (1,'Alpha',?,?)")
        .bind(OLD)
        .bind(OLD)
        .execute(&mut *tx)
        .await?;
    for (id, name) in [(1i64, "write"), (2, "review")] {
        sqlx::query(
            "INSERT INTO tasks (id, project_id, name, created_at, updated_at) VALUES (?,1,?,?,?)",
        )
        .bind(id)
        .bind(name)
        .bind(OLD)
        .bind(OLD)
        .execute(&mut *tx)
        .await?;
    }
    for (id, name, at, at0, d, tm) in [
        (
            1i64,
            "kickoff",
            "2026-12-05 08:30:00.250000",
            "2026-12-05 08:30:00",
            "2026-12-05",
            "08:30:15",
        ),
        (
            2,
            "standup",
            "2026-12-06 09:00:00.000001",
            "2026-12-06 09:00:00",
            "2026-12-06",
            "09:00:00",
        ),
        (
            3,
            "retro",
            "2026-12-09 17:45:30.999999",
            "2026-12-09 17:45:31",
            "2026-12-09",
            "17:45:30",
        ),
    ] {
        sqlx::query("INSERT INTO events (id, name, starts_at, starts_at0, on_date, at_time, created_at, updated_at) VALUES (?,?,?,?,?,?,?,?)")
            .bind(id).bind(name).bind(at).bind(at0).bind(d).bind(tm).bind(OLD).bind(OLD)
            .execute(&mut *tx).await?;
    }
    tx.commit().await?;
    Ok(())
}
