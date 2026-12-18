//! Recruiting seed over raw sqlx. Eight candidates, four jobs, fourteen applications, five skills,
//! habtm links and six interviews. Timestamps `YYYY-MM-DD HH:MM:SS.ffffff`.

#[path = "../seedvary.rs"]
mod seedvary;

use sqlx::{Connection, SqliteConnection};

pub const NOW: &str = "2025-01-01 00:30:00.000000";

/// (name, email, stage, score)
const CANDIDATES: &[(&str, &str, &str, Option<i32>)] = &[
    ("Ada", "ada@x.io", "interview", Some(91)),
    ("Bo", "bo@x.io", "screening", Some(70)),
    ("Cy", "cy@x.io", "applied", None),
    ("Di", "di@x.io", "offer", Some(88)),
    ("Ed", "ed@x.io", "rejected", Some(40)),
    ("Fay", "fay@x.io", "hired", Some(95)),
    ("Gus", "gus@x.io", "applied", None),
    ("Hal", "hal@x.io", "interview", Some(70)),
];
const JOBS: &[(&str, &str)] = &[
    ("Backend Engineer", "eng"),
    ("Designer", "design"),
    ("Data Analyst", "data"),
    ("Intern", "eng"),
];
/// (candidate, job, status, rating)
const APPS: &[(i64, i64, &str, Option<i32>)] = &[
    (1, 1, "open", Some(9)),
    (1, 3, "open", Some(7)),
    (2, 1, "open", Some(6)),
    (2, 2, "open", None),
    (3, 2, "open", None),
    (4, 1, "offer", Some(8)),
    (4, 3, "open", Some(8)),
    (5, 1, "rejected", Some(3)),
    (5, 4, "rejected", Some(2)),
    (6, 1, "hired", Some(10)),
    (6, 3, "closed", Some(9)),
    (7, 2, "open", None),
    (8, 1, "open", Some(6)),
    (8, 4, "open", Some(6)),
];
const SKILLS: &[&str] = &["rust", "sql", "figma", "python", "ruby"];
/// (candidate, skill)
const CAND_SKILLS: &[(i64, i64)] = &[
    (1, 1),
    (1, 2),
    (2, 2),
    (2, 4),
    (3, 3),
    (4, 1),
    (4, 2),
    (4, 4),
    (5, 5),
    (6, 1),
    (6, 2),
    (8, 1),
];
/// (application, round, points)
const INTERVIEWS: &[(i64, i32, i32)] = &[
    (1, 1, 8),
    (1, 2, 9),
    (3, 1, 5),
    (6, 1, 7),
    (6, 2, 9),
    (10, 1, 10),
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
    for (i, (name, email, stage, score)) in CANDIDATES.iter().enumerate() {
        sqlx::query("INSERT INTO candidates (id, name, email, stage, score, created_at, updated_at) VALUES (?,?,?,?,?,?,?)")
            .bind(i as i64 + 1).bind(name).bind(email).bind(stage).bind(score).bind(NOW).bind(NOW)
            .execute(&mut *tx).await?;
    }
    let mut counts = vec![0i64; JOBS.len() + 1];
    for (_, j, _, _) in APPS {
        counts[*j as usize] += 1;
    }
    for (i, (title, dept)) in JOBS.iter().enumerate() {
        sqlx::query("INSERT INTO jobs (id, title, dept, applications_count, created_at, updated_at) VALUES (?,?,?,?,?,?)")
            .bind(i as i64 + 1).bind(title).bind(dept).bind(counts[i + 1]).bind(NOW).bind(NOW)
            .execute(&mut *tx).await?;
    }
    for (i, (cand, job, status, rating)) in APPS.iter().enumerate() {
        sqlx::query("INSERT INTO applications (id, candidate_id, job_id, status, rating, applied_at) VALUES (?,?,?,?,?,?)")
            .bind(i as i64 + 1).bind(cand).bind(job).bind(status).bind(rating).bind(NOW)
            .execute(&mut *tx).await?;
    }
    for (i, name) in SKILLS.iter().enumerate() {
        sqlx::query("INSERT INTO skills (id, name) VALUES (?,?)")
            .bind(i as i64 + 1)
            .bind(name)
            .execute(&mut *tx)
            .await?;
    }
    for (cand, skill) in CAND_SKILLS {
        sqlx::query("INSERT INTO candidates_skills (candidate_id, skill_id) VALUES (?,?)")
            .bind(cand)
            .bind(skill)
            .execute(&mut *tx)
            .await?;
    }
    for (i, (app, round, points)) in INTERVIEWS.iter().enumerate() {
        sqlx::query("INSERT INTO interviews (id, application_id, round, points) VALUES (?,?,?,?)")
            .bind(i as i64 + 1)
            .bind(app)
            .bind(round)
            .bind(points)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(())
}
