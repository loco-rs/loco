//! Deterministic LMS seed over raw sqlx (CONVENTIONS section 1). Fixed data, no randomness:
//! anchors only (ids 1-99), timestamps are exactly `NOW`.

#[path = "../seedvary.rs"]
mod seedvary;

use sqlx::{Connection, SqliteConnection};

pub const NOW: &str = "2026-03-01 12:00:00.000000";

const USERS: &[(i64, &str)] = &[
    (1, "ann"),
    (2, "bob"),
    (3, "cy"),
    (4, "di"),
    (5, "ed"),
    (6, "flo"),
];

/// (id, slug, title, level, prerequisite)
const COURSES: &[(i64, &str, &str, &str, Option<i64>)] = &[
    (1, "intro", "Intro", "beginner", None),
    (2, "ownership", "Ownership", "beginner", Some(1)),
    (3, "async", "Async", "advanced", Some(2)),
    (4, "systems", "Systems", "advanced", Some(3)),
    (5, "sql", "SQL", "beginner", None),
    (6, "tuning", "Tuning", "advanced", Some(5)),
];

/// (id, course, position, max points)
const MODULES: &[(i64, i64, i32, i32)] = &[
    (1, 1, 1, 50),
    (2, 1, 2, 50),
    (3, 1, 3, 100),
    (4, 2, 1, 50),
    (5, 2, 2, 50),
    (6, 2, 3, 100),
    (7, 3, 1, 50),
    (8, 3, 2, 50),
    (9, 3, 3, 100),
    (10, 5, 1, 50),
    (11, 5, 2, 50),
    (12, 5, 3, 100),
    (13, 4, 1, 100),
    (14, 4, 2, 100),
    (15, 6, 1, 100),
    (16, 6, 2, 100),
];

/// (id, user, course, status, completed)
const ENROLLMENTS: &[(i64, i64, i64, &str, bool)] = &[
    (1, 1, 1, "completed", true),
    (2, 2, 1, "active", false),
    (3, 3, 1, "completed", true),
    (4, 4, 1, "active", false),
    (5, 5, 1, "active", false),
    (6, 1, 2, "completed", true),
    (7, 1, 3, "active", false),
    (8, 2, 2, "active", false),
    (9, 3, 5, "active", false),
    (10, 4, 5, "active", false),
];

/// (enrollment, module, points, attempts)
const PROGRESS: &[(i64, i64, i32, i32)] = &[
    (1, 1, 50, 1),
    (1, 2, 50, 2),
    (1, 3, 100, 1),
    (2, 1, 30, 2),
    (2, 2, 40, 1),
    (3, 1, 50, 1),
    (3, 2, 50, 1),
    (3, 3, 100, 3),
    (4, 1, 30, 1),
    (4, 2, 50, 1),
    (5, 1, 30, 1),
    (5, 2, 40, 2),
    (6, 4, 50, 1),
    (6, 5, 50, 1),
    (6, 6, 90, 2),
    (7, 7, 20, 1),
    (9, 10, 50, 1),
    (9, 11, 50, 1),
    (10, 10, 50, 1),
    (10, 11, 50, 1),
    (10, 12, 100, 1),
];

/// (id, enrollment, module, answers, score)
const ATTEMPTS: &[(i64, i64, i64, &str, i32)] = &[
    (1, 2, 1, r#"{"q1":"a","q2":"c"}"#, 1),
    (2, 2, 1, r#"{"q1":"b","q2":"c"}"#, 2),
    (3, 2, 2, r#"{"q1":"b","q2":"x","note":null}"#, 1),
    (
        4,
        4,
        1,
        r#"{"q1":"b","q2":"c","meta":{"secs":42,"tags":["fast","é"]}}"#,
        2,
    ),
];

/// (id, enrollment, code)
const CERTIFICATES: &[(i64, i64, &str)] =
    &[(1, 1, "CERT-1-1"), (2, 3, "CERT-1-3"), (3, 6, "CERT-2-1")];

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
    for (id, name) in USERS {
        sqlx::query("INSERT INTO users (id, name, email) VALUES (?, ?, ?)")
            .bind(id)
            .bind(name)
            .bind(format!("{name}@example.test"))
            .execute(&mut *tx)
            .await?;
    }
    for (id, slug, title, level, _) in COURSES {
        sqlx::query("INSERT INTO courses (id, slug, title, level) VALUES (?, ?, ?, ?)")
            .bind(id)
            .bind(slug)
            .bind(title)
            .bind(level)
            .execute(&mut *tx)
            .await?;
    }
    for (id, _, _, _, pre) in COURSES {
        sqlx::query("UPDATE courses SET prerequisite_id = ? WHERE id = ?")
            .bind(pre)
            .bind(id)
            .execute(&mut *tx)
            .await?;
    }
    for (id, course, pos, max) in MODULES {
        sqlx::query("INSERT INTO modules (id, course_id, position, title, max_points) VALUES (?, ?, ?, ?, ?)")
            .bind(id).bind(course).bind(pos).bind(format!("Module {course}.{pos}")).bind(max)
            .execute(&mut *tx)
            .await?;
    }
    for (id, user, course, status, done) in ENROLLMENTS {
        sqlx::query("INSERT INTO enrollments (id, user_id, course_id, status, enrolled_at, completed_at) VALUES (?, ?, ?, ?, ?, ?)")
            .bind(id).bind(user).bind(course).bind(status).bind(NOW).bind(done.then_some(NOW))
            .execute(&mut *tx)
            .await?;
    }
    for (e, m, points, attempts) in PROGRESS {
        sqlx::query("INSERT INTO module_progress (enrollment_id, module_id, points, attempts, touched_at) VALUES (?, ?, ?, ?, ?)")
            .bind(e).bind(m).bind(points).bind(attempts).bind(NOW)
            .execute(&mut *tx)
            .await?;
    }
    for (id, e, m, answers, score) in ATTEMPTS {
        sqlx::query("INSERT INTO quiz_attempts (id, enrollment_id, module_id, answers, score, submitted_at) VALUES (?, ?, ?, ?, ?, ?)")
            .bind(id).bind(e).bind(m).bind(answers).bind(score).bind(NOW)
            .execute(&mut *tx)
            .await?;
    }
    for (id, e, code) in CERTIFICATES {
        sqlx::query(
            "INSERT INTO certificates (id, enrollment_id, code, issued_at) VALUES (?, ?, ?, ?)",
        )
        .bind(id)
        .bind(e)
        .bind(code)
        .bind(NOW)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await
}
