//! Deterministic seed over raw sqlx (CONVENTIONS section 1).

#[path = "../seedvary.rs"]
mod seedvary;

use sqlx::{Connection, SqliteConnection};

pub async fn seed(url: &str) -> Result<(), sqlx::Error> {
    seed_base(url).await?;
    seedvary::vary_tables(
        url,
        &[
            "companies",
            "employees",
            "notes",
            "locks",
            "guards",
            "projects",
            "memos",
            "tasks",
            "subtasks",
            "skills",
            "assignments",
        ],
    )
    .await
}

async fn seed_base(url: &str) -> Result<(), sqlx::Error> {
    let mut conn = SqliteConnection::connect(url).await?;
    let mut tx = conn.begin().await?;
    for (id, name) in [
        (1, "acme"),
        (2, "locked"),
        (3, "guarded"),
        (4, "holder"),
        (5, "plain"),
    ] {
        sqlx::query("INSERT INTO companies (id, name) VALUES (?,?)")
            .bind(id)
            .bind(name)
            .execute(&mut *tx)
            .await?;
    }
    for (id, company, name) in [(1, 1, "e1"), (2, 1, "e2"), (3, 5, "e3")] {
        sqlx::query("INSERT INTO employees (id, company_id, name) VALUES (?,?,?)")
            .bind(id)
            .bind(company)
            .bind(name)
            .execute(&mut *tx)
            .await?;
    }
    for (id, company, label) in [(1, 1, "l1"), (2, 5, "l2")] {
        sqlx::query("INSERT INTO logos (id, company_id, label) VALUES (?,?,?)")
            .bind(id)
            .bind(company)
            .bind(label)
            .execute(&mut *tx)
            .await?;
    }
    for (id, company, body) in [(1, 1, "n1"), (2, 1, "n2")] {
        sqlx::query("INSERT INTO notes (id, company_id, body) VALUES (?,?,?)")
            .bind(id)
            .bind(company)
            .bind(body)
            .execute(&mut *tx)
            .await?;
    }
    for (id, company, body) in [(1, 1, "m1"), (2, 1, "m2")] {
        sqlx::query("INSERT INTO memos (id, company_id, body) VALUES (?,?,?)")
            .bind(id)
            .bind(company)
            .bind(body)
            .execute(&mut *tx)
            .await?;
    }
    sqlx::query("INSERT INTO locks (id, company_id, label) VALUES (1, 2, 'k1')")
        .execute(&mut *tx)
        .await?;
    sqlx::query("INSERT INTO guards (id, company_id, label) VALUES (1, 3, 'g1')")
        .execute(&mut *tx)
        .await?;
    for (id, company, name) in [(1, 1, "pa"), (2, 1, "pb")] {
        sqlx::query("INSERT INTO projects (id, company_id, name) VALUES (?,?,?)")
            .bind(id)
            .bind(company)
            .bind(name)
            .execute(&mut *tx)
            .await?;
    }
    for (id, project, name) in [(1, 1, "t1"), (2, 1, "t2"), (3, 2, "t3")] {
        sqlx::query("INSERT INTO tasks (id, project_id, name) VALUES (?,?,?)")
            .bind(id)
            .bind(project)
            .bind(name)
            .execute(&mut *tx)
            .await?;
    }
    for (id, task, name) in [(1, 1, "s1"), (2, 1, "s2"), (3, 3, "s3")] {
        sqlx::query("INSERT INTO subtasks (id, task_id, name) VALUES (?,?,?)")
            .bind(id)
            .bind(task)
            .bind(name)
            .execute(&mut *tx)
            .await?;
    }
    for (id, name) in [(1, "rust"), (2, "ruby")] {
        sqlx::query("INSERT INTO skills (id, name) VALUES (?,?)")
            .bind(id)
            .bind(name)
            .execute(&mut *tx)
            .await?;
    }
    for (id, employee, skill) in [(1, 3, 1), (2, 3, 2)] {
        sqlx::query("INSERT INTO assignments (id, employee_id, skill_id) VALUES (?,?,?)")
            .bind(id)
            .bind(employee)
            .bind(skill)
            .execute(&mut *tx)
            .await?;
    }
    sqlx::query("INSERT INTO badges (id, holder_id, label) VALUES (1, 4, 'b1')")
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(())
}
