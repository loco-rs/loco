//! Workflow seed over raw sqlx: four projects (draft, active, archived), nine tasks. updated_at is 00:00, the run clock 00:30.

#[path = "../seedvary.rs"]
mod seedvary;

use sqlx::{Connection, SqliteConnection};

const TS: &str = "2025-01-01 00:00:00.000000";
/// (name, status, priority)
const PROJECTS: &[(&str, &str, i32)] = &[
    ("Alpha", "active", 3),
    ("Beta", "draft", 1),
    ("Gamma", "archived", 2),
    ("Delta", "active", 5),
];
/// (project, title, state, hours)
const TASKS: &[(i64, &str, &str, i32)] = &[
    (1, "design", "done", 5),
    (1, "build", "doing", 8),
    (1, "ship", "todo", 2),
    (2, "outline", "todo", 1),
    (3, "wrap up", "done", 3),
    (3, "archive", "done", 1),
    (4, "plan", "done", 4),
    (4, "code", "doing", 6),
    (4, "test", "todo", 3),
];

pub async fn seed(url: &str, _scale: u32, _seed: u64) -> Result<(), sqlx::Error> {
    seed_base(url, _scale, _seed).await?;
    seedvary::vary(url).await
}

async fn seed_base(url: &str, _scale: u32, _seed: u64) -> Result<(), sqlx::Error> {
    let mut c = SqliteConnection::connect(url).await?;
    sqlx::query("PRAGMA foreign_keys = ON")
        .execute(&mut c)
        .await?;
    let mut tx = c.begin().await?;
    for (i, (n, s, p)) in PROJECTS.iter().enumerate() {
        sqlx::query("INSERT INTO projects (id, name, status, priority, lock_version, created_at, updated_at) VALUES (?,?,?,?,0,?,?)")
            .bind(i as i64 + 1).bind(n).bind(s).bind(p).bind(TS).bind(TS)
            .execute(&mut *tx).await?;
    }
    for (i, (p, t, s, h)) in TASKS.iter().enumerate() {
        sqlx::query("INSERT INTO tasks (id, project_id, title, state, hours, created_at, updated_at) VALUES (?,?,?,?,?,?,?)")
            .bind(i as i64 + 1).bind(p).bind(t).bind(s).bind(h).bind(TS).bind(TS)
            .execute(&mut *tx).await?;
    }
    tx.commit().await?;
    Ok(())
}
