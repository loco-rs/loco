//! School seed (anchors 1-99, shape rows 100-999). SQLite only; the PG tier loads the snapshot
//! (corpus_diff.py). Deterministic: no clock, no random source.

#[path = "../seedvary.rs"]
mod seedvary;

use chrono::DateTime;
use sqlx::{Connection, SqliteConnection};

pub const NOW: i64 = 1_772_809_200;

pub fn db_ts(utc: i64) -> String {
    DateTime::from_timestamp(utc, 0)
        .unwrap()
        .format("%Y-%m-%d %H:%M:%S.000000")
        .to_string()
}

/// (id, code, title, credits, capacity)
pub const COURSES: &[(i64, &str, &str, i32, i32)] = &[
    (1, "MATH101", "Calculus I", 4, 30),
    (2, "MATH201", "Calculus II", 4, 30),
    (3, "MATH301", "Analysis", 3, 20),
    (4, "CS101", "Programming", 4, 30),
    (5, "CS201", "Data structures", 3, 25),
    (6, "CS301", "Algorithms", 3, 25),
    (7, "CS401", "Compilers", 3, 15),
    (8, "ART100", "Drawing", 2, 2),
    (9, "LAB1", "Open lab", 1, 1),
];

/// (course, required, minimum grade)
pub const PREREQS: &[(i64, i64, &str)] = &[
    (2, 1, "2.00"),
    (3, 2, "2.00"),
    (5, 4, "2.00"),
    (5, 1, "2.00"),
    (6, 5, "2.00"),
    (7, 6, "2.50"),
    (7, 3, "2.50"),
    (6, 4, "3.00"),
];

/// (id, email, name, standing)
pub const STUDENTS: &[(i64, &str, &str, &str)] = &[
    (1, "ana@school.test", "Ana", "good"),
    (2, "ben@school.test", "Ben", "probation"),
    (3, "cy@school.test", "Cy", "good"),
    (4, "dee@school.test", "Dee", "good"),
    (5, "eli@school.test", "Eli", "good"),
    (6, "fay@school.test", "Fay", "good"),
];

/// (student, course, term, status, grade)
pub const ENROLLS: &[(i64, i64, &str, &str, Option<&str>)] = &[
    (1, 1, "2025F", "completed", Some("3.70")),
    (1, 2, "2025F", "completed", Some("3.30")),
    (1, 4, "2025F", "completed", Some("4.00")),
    (1, 5, "2026S", "enrolled", None),
    (2, 1, "2025F", "completed", Some("2.00")),
    (2, 4, "2025F", "completed", Some("1.00")),
    (2, 8, "2026S", "enrolled", None),
    (3, 1, "2025F", "completed", Some("3.00")),
    (3, 4, "2025F", "completed", Some("3.00")),
    (3, 2, "2025F", "completed", Some("2.70")),
    (3, 5, "2025F", "completed", Some("3.30")),
    (3, 3, "2026S", "enrolled", None),
    (4, 8, "2026S", "enrolled", None),
    (4, 1, "2025F", "dropped", None),
    (5, 8, "2026S", "waitlisted", None),
];

pub async fn seed_with(
    url: &str,
    _seed: u64,
    scale: u32,
    shapes: &[String],
) -> Result<(), sqlx::Error> {
    seed_with_base(url, _seed, scale, shapes).await?;
    seedvary::vary(url).await
}

async fn seed_with_base(
    url: &str,
    _seed: u64,
    scale: u32,
    shapes: &[String],
) -> Result<(), sqlx::Error> {
    let mut c = SqliteConnection::connect(url).await?;
    sqlx::query("PRAGMA foreign_keys = ON")
        .execute(&mut c)
        .await?;
    let mut tx = c.begin().await?;
    let now = db_ts(NOW);
    let scale = i64::from(scale.max(1));
    let on = |s: &str| shapes.iter().any(|x| x == s);

    for (id, code, title, cr, cap) in COURSES {
        sqlx::query("INSERT INTO courses (id, code, title, credits, capacity, created_at, updated_at) VALUES (?,?,?,?,?,?,?)")
            .bind(id).bind(code).bind(title).bind(cr).bind(cap).bind(&now).bind(&now)
            .execute(&mut *tx).await?;
    }
    // a chain of generated courses g0 <- g1 <- ... <- g9 (each requires the one before)
    for k in 0..10 * scale {
        sqlx::query("INSERT INTO courses (id, code, title, credits, capacity, created_at, updated_at) VALUES (?,?,?,?,?,?,?)")
            .bind(100 + k).bind(format!("G{:04}", k)).bind(format!("Generated {k}")).bind(1 + k % 4).bind(10 + k % 7)
            .bind(&now).bind(&now).execute(&mut *tx).await?;
        if k % 10 != 0 {
            sqlx::query(
                "INSERT INTO prerequisites (course_id, required_id, min_grade) VALUES (?,?,'1.00')",
            )
            .bind(100 + k)
            .bind(99 + k)
            .execute(&mut *tx)
            .await?;
        }
    }
    for (c, r, g) in PREREQS {
        sqlx::query("INSERT INTO prerequisites (course_id, required_id, min_grade) VALUES (?,?,?)")
            .bind(c)
            .bind(r)
            .bind(g)
            .execute(&mut *tx)
            .await?;
    }
    for (id, email, name, standing) in STUDENTS {
        sqlx::query("INSERT INTO students (id, email, name, standing, created_at, updated_at) VALUES (?,?,?,?,?,?)")
            .bind(id).bind(email).bind(name).bind(standing).bind(&now).bind(&now)
            .execute(&mut *tx).await?;
    }
    // generated students: pool for the races and the paging step
    for k in 0..20 * scale {
        sqlx::query("INSERT INTO students (id, email, name, standing, created_at, updated_at) VALUES (?,?,?,'good',?,?)")
            .bind(100 + k).bind(format!("s{:03}@school.test", k)).bind(format!("Student {k}"))
            .bind(&now).bind(&now).execute(&mut *tx).await?;
    }
    for (s, c, t, st, g) in ENROLLS {
        sqlx::query("INSERT INTO enrollments (student_id, course_id, term, status, grade, created_at, updated_at) VALUES (?,?,?,?,?,?,?)")
            .bind(s).bind(c).bind(t).bind(st).bind(g).bind(&now).bind(&now)
            .execute(&mut *tx).await?;
    }
    if on("S.rows.large") {
        let n = (20_000 * scale).min(200_000);
        sqlx::query("WITH RECURSIVE c(i) AS (SELECT 0 UNION ALL SELECT i+1 FROM c WHERE i < ?) INSERT INTO students (email, name, standing, created_at, updated_at) SELECT 'bulk' || i || '@school.test', 'Bulk', 'good', ?, ? FROM c")
            .bind(n - 1).bind(&now).bind(&now).execute(&mut *tx).await?;
    }
    tx.commit().await?;
    Ok(())
}
