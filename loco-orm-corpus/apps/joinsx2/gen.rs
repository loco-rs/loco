//! Joinsx2 seed over raw sqlx: departments, employees with a manager, projects and assignments.

#[path = "../seedvary.rs"]
mod seedvary;

use sqlx::{Connection, SqliteConnection};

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
    for (id, name) in [(1i64, "eng"), (2, "ops")] {
        sqlx::query("INSERT INTO depts (id, name) VALUES (?,?)")
            .bind(id)
            .bind(name)
            .execute(&mut *tx)
            .await?;
    }
    // (id, name, manager, dept)
    for (id, name, mgr, dept) in [
        (1i64, "ann", None, 1i64),
        (2, "bob", Some(1i64), 1),
        (3, "cy", Some(1), 2),
        (4, "di", Some(2), 1),
        (5, "ed", None, 2),
    ] {
        sqlx::query("INSERT INTO employees (id, name, manager_id, dept_id) VALUES (?,?,?,?)")
            .bind(id)
            .bind(name)
            .bind(mgr)
            .bind(dept)
            .execute(&mut *tx)
            .await?;
    }
    for (id, name, active) in [
        (1i64, "alpha", true),
        (2, "beta", true),
        (3, "gamma", false),
    ] {
        sqlx::query("INSERT INTO projects (id, name, active) VALUES (?,?,?)")
            .bind(id)
            .bind(name)
            .bind(active)
            .execute(&mut *tx)
            .await?;
    }
    for (id, emp, proj, role) in [
        (1i64, 1i64, 1i64, "lead"),
        (2, 2, 1, "dev"),
        (3, 2, 2, "lead"),
        (4, 3, 2, "dev"),
        (5, 4, 3, "dev"),
        (6, 4, 1, "dev"),
    ] {
        sqlx::query("INSERT INTO assignments (id, employee_id, project_id, role) VALUES (?,?,?,?)")
            .bind(id)
            .bind(emp)
            .bind(proj)
            .bind(role)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await
}
