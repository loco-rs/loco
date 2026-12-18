//! Deterministic hand-written seed over raw sqlx, run against the FIRST migration's schema
//! (the issue body column is still `body`; the second migration renames it over these rows).

#[path = "../seedvary.rs"]
mod seedvary;

use sqlx::{Connection, SqliteConnection};

pub const NOW: &str = "2026-03-01 12:00:00.000000";
pub const NOW_SECS: i64 = 1_772_366_400; // 2026-03-01T12:00:00Z

const USERS: &[(i64, &str, &str)] = &[
    (1, "Ada", "ada@example.org"),
    (2, "Grace", "grace@example.org"),
    (3, "Linus", "linus@example.org"),
    (4, "Margaret", "margaret@example.org"),
];

const PROJECTS: &[(i64, &str, &str)] = &[
    (1, "WEB", "Website"),
    (2, "API", "Backend API"),
    (3, "OPS", "Operations"),
];

const LABELS: &[(i64, &str, &str)] = &[
    (1, "bug", "d73a4a"),
    (2, "feature", "0075ca"),
    (3, "docs", "0e8a16"),
    (4, "urgent", "e99695"),
];

// (id, project, assignee, title, body, state, priority, deleted)
type Row = (
    i64,
    i64,
    Option<i64>,
    &'static str,
    Option<&'static str>,
    &'static str,
    i32,
    bool,
);
const ISSUES: &[Row] = &[
    (
        1,
        1,
        Some(1),
        "Crash on login",
        Some("500 after submitting the login form"),
        "open",
        1,
        false,
    ),
    (2, 1, Some(2), "Login page typo", None, "resolved", 3, false),
    (
        3,
        1,
        None,
        "Add dark mode",
        Some("Users ask for a dark theme"),
        "open",
        3,
        false,
    ),
    (
        4,
        1,
        Some(1),
        "Docs: install guide",
        Some("Missing the Windows steps"),
        "in_progress",
        2,
        false,
    ),
    (
        5,
        1,
        Some(3),
        "Slow SEARCH query",
        Some("Search takes 4s on the issues page"),
        "in_progress",
        1,
        false,
    ),
    (6, 1, Some(4), "Footer links 404", None, "closed", 3, false),
    (
        7,
        2,
        Some(2),
        "Search is case sensitive",
        Some("search for 'Login' finds nothing"),
        "open",
        2,
        false,
    ),
    (
        8,
        2,
        Some(3),
        "Rate limit headers",
        Some("Add X-RateLimit headers"),
        "open",
        2,
        false,
    ),
    (
        9,
        2,
        None,
        "Paginate /issues",
        Some("Return 20 per page"),
        "open",
        2,
        false,
    ),
    (
        10,
        2,
        Some(1),
        "Deadlock on bulk update",
        Some("Seen in the nightly job"),
        "in_progress",
        1,
        false,
    ),
    (
        11,
        2,
        Some(2),
        "OpenAPI spec out of date",
        None,
        "resolved",
        3,
        false,
    ),
    (
        12,
        2,
        Some(4),
        "Remove v1 endpoints",
        Some("Deprecated since 2025"),
        "closed",
        3,
        false,
    ),
    (
        13,
        2,
        Some(3),
        "Webhook retries",
        Some("Retry with backoff"),
        "open",
        2,
        false,
    ),
    (
        14,
        1,
        Some(2),
        "Spam issue (removed)",
        Some("login spam"),
        "open",
        2,
        true,
    ),
];

// (id, issue, author, body)
const COMMENTS: &[(i64, i64, i64, &str)] = &[
    (1, 1, 2, "Reproduced on Firefox."),
    (2, 1, 1, "Fix in review."),
    (3, 1, 3, "Also fails on Safari."),
    (4, 2, 1, "Typo fixed."),
    (5, 5, 4, "Index needed on title."),
    (6, 5, 3, "Working on it."),
    (7, 7, 1, "LIKE vs ILIKE?"),
    (8, 10, 2, "Lock ordering issue."),
    (9, 10, 4, "Added a test."),
    (10, 4, 2, "Thanks!"),
    (11, 14, 4, "spam"),
];

// (issue, label)
const ISSUE_LABELS: &[(i64, i64)] = &[
    (1, 1),
    (1, 4),
    (2, 1),
    (3, 2),
    (4, 3),
    (5, 1),
    (7, 1),
    (8, 2),
    (9, 2),
    (10, 1),
    (10, 4),
    (11, 3),
    (13, 2),
    (14, 1),
];

fn at(day: i64) -> String {
    format!("2026-02-{:02} 10:00:00.000000", day)
}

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
    for (id, name, email) in USERS {
        sqlx::query(
            "INSERT INTO users (id, name, email, created_at, updated_at) VALUES (?,?,?,?,?)",
        )
        .bind(id)
        .bind(name)
        .bind(email)
        .bind(NOW)
        .bind(NOW)
        .execute(&mut *tx)
        .await?;
    }
    for (id, code, name) in PROJECTS {
        let n = ISSUES.iter().filter(|i| i.1 == *id && !i.7).count() as i32;
        sqlx::query("INSERT INTO projects (id, code, name, issues_count, created_at, updated_at) VALUES (?,?,?,?,?,?)")
            .bind(id).bind(code).bind(name).bind(n).bind(NOW).bind(NOW).execute(&mut *tx).await?;
    }
    for (id, name, color) in LABELS {
        sqlx::query("INSERT INTO labels (id, name, color) VALUES (?,?,?)")
            .bind(id)
            .bind(name)
            .bind(color)
            .execute(&mut *tx)
            .await?;
    }
    for (id, project, assignee, title, body, state, prio, deleted) in ISSUES {
        let n = COMMENTS.iter().filter(|c| c.1 == *id).count() as i32;
        sqlx::query("INSERT INTO issues (id, project_id, assignee_id, title, body, state, priority, comments_count, deleted_at, created_at, updated_at) VALUES (?,?,?,?,?,?,?,?,?,?,?)")
            .bind(id).bind(project).bind(assignee).bind(title).bind(body).bind(state).bind(prio).bind(n)
            .bind(if *deleted { Some(NOW) } else { None })
            .bind(at(*id)).bind(at(*id)).execute(&mut *tx).await?;
    }
    for (id, issue, author, body) in COMMENTS {
        sqlx::query("INSERT INTO comments (id, issue_id, author_id, body, created_at, updated_at) VALUES (?,?,?,?,?,?)")
            .bind(id).bind(issue).bind(author).bind(body).bind(at(*id + 10)).bind(at(*id + 10)).execute(&mut *tx).await?;
    }
    for (issue, label) in ISSUE_LABELS {
        sqlx::query("INSERT INTO issues_labels (issue_id, label_id) VALUES (?,?)")
            .bind(issue)
            .bind(label)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await
}
