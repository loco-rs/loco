//! Advquery seed over raw sqlx: three departments, twelve employees in a management tree.

#[path = "../seedvary.rs"]
mod seedvary;

use sqlx::{Connection, SqliteConnection};

const DEPTS: &[(i64, &str)] = &[(1, "eng"), (2, "ops"), (3, "sales")];

type EmployeeRow = (i64, i64, &'static str, &'static str, i64, Option<i64>, i64);
/// (id, dept, name, role, salary, manager, active)
const EMPLOYEES: &[EmployeeRow] = &[
    (1, 1, "Ada", "lead", 200, None, 1),
    (2, 1, "Bo", "dev", 120, Some(1), 1),
    (3, 1, "Cy", "dev", 110, Some(2), 1),
    (4, 1, "Di", "dev", 90, Some(2), 0),
    (5, 2, "Ed", "lead", 150, Some(1), 1),
    (6, 2, "Flo", "ops", 80, Some(5), 1),
    (7, 2, "Gus", "ops", 85, Some(5), 1),
    (8, 2, "Hal", "ops", 70, Some(6), 0),
    (9, 3, "Ivy", "sales", 95, Some(1), 1),
    (10, 3, "Jo", "sales", 60, Some(9), 1),
    (11, 3, "Kai", "lead", 130, Some(1), 1),
    (12, 1, "Lu", "intern", 30, Some(3), 1),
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
    for (id, name) in DEPTS {
        sqlx::query("INSERT INTO depts (id, name) VALUES (?,?)")
            .bind(id)
            .bind(name)
            .execute(&mut *tx)
            .await?;
    }
    for (id, dept, name, role, salary, manager, active) in EMPLOYEES {
        sqlx::query("INSERT INTO employees (id, dept_id, name, role, salary, manager_id, active) VALUES (?,?,?,?,?,?,?)")
            .bind(id).bind(dept).bind(name).bind(role).bind(salary).bind(manager).bind(active)
            .execute(&mut *tx).await?;
    }
    tx.commit().await?;
    Ok(())
}
