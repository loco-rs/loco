//! Deterministic hand-written seed over raw sqlx (CONVENTIONS section 1). Timestamps are
//! `YYYY-MM-DD HH:MM:SS.ffffff`; NOW is 2026-03-01 12:00:00Z.

#[path = "../seedvary.rs"]
mod seedvary;

use sqlx::{Connection, SqliteConnection};

pub const NOW_SECS: i64 = 1_772_366_400; // 2026-03-01T12:00:00Z

const SECTIONS: &[(i64, &str, &str)] = &[
    (1, "world", "World"),
    (2, "tech", "Technology"),
    (3, "culture", "Kultur & Arts"),
];

const AUTHORS: &[(i64, &str, &str, Option<&str>)] = &[
    (1, "Ana Ruiz", "ana", Some("Foreign desk")),
    (2, "Bjørn Håkansen", "bjorn", None),
    (3, "Chidi Okafor", "chidi", Some("Writes about databases")),
    (4, "Dana Lee", "dana", None),
];

const TAGS: &[(i64, &str)] = &[
    (1, "election"),
    (2, "climate"),
    (3, "rust"),
    (4, "databases"),
    (5, "film"),
    (6, "économie"),
];

// (id, section, author, slug, title, body, status, publish_at, published_at, views, revision_no)
type A = (
    i64,
    i64,
    i64,
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    Option<&'static str>,
    Option<&'static str>,
    i32,
    i32,
);
const ARTICLES: &[A] = &[
    (1, 1, 1, "election-results", "Election results spark debate",
     "Voters across the country went to the polls and the election results sparked a heated debate about turnout.",
     "published", None, Some("2026-02-01 08:00:00.000000"), 120, 2),
    (2, 1, 1, "climate-summit", "Climate summit ends in deal",
     "Delegates at the climate summit agreed a deal on emissions after two weeks of talks.",
     "published", None, Some("2026-02-10 09:30:00.000000"), 80, 0),
    (3, 1, 2, "election-recount", "Recount ordered after close election",
     "A recount was ordered after the election was decided by a few hundred votes. Officials said the recount would take days.",
     "published", None, Some("2026-02-20 07:15:00.000000"), 300, 1),
    (4, 2, 3, "rust-database", "A database written in Rust",
     "The new database engine is written in Rust and promises fast queries and safe concurrency.",
     "published", None, Some("2026-02-15 12:00:00.000000"), 450, 0),
    (5, 2, 3, "postgres-search", "Full text search in Postgres",
     "Postgres ships full text search with ranking, stemming and GIN indexes for fast queries on every database.",
     "published", None, Some("2026-02-25 10:00:00.000000"), 210, 1),
    (6, 2, 2, "sqlite-tips", "SQLite tips",
     "Ten tips for running SQLite in production with a fast database.",
     "published", None, Some("2026-01-30 16:45:00.000000"), 60, 0),
    (7, 3, 1, "film-festival", "Film festival opens",
     "The festival opens tonight with a retrospective of silent film and a new documentary.",
     "published", None, Some("2026-02-27 18:00:00.000000"), 33, 0),
    (8, 3, 2, "cafe-culture", "Café culture in Göteborg",
     "Cafés in Göteborg are reviving the old fika tradition; locals queue for cinnamon buns.",
     "published", None, Some("2026-02-05 11:20:00.000000"), 12, 0),
    (9, 1, 1, "budget-preview", "Budget preview",
     "The budget will be presented next week. Economists expect climate spending to rise.",
     "scheduled", Some("2026-02-28 09:00:00.000000"), None, 0, 0),
    (10, 2, 3, "release-notes", "Release notes",
     "Upcoming release of the database driver with a faster query planner.",
     "scheduled", Some("2026-03-01 12:00:00.000000"), None, 0, 0),
    (11, 3, 2, "spring-season", "Spring season",
     "The spring season preview of film and theatre.",
     "scheduled", Some("2026-03-01 12:00:01.000000"), None, 0, 0),
    (12, 1, 1, "draft-analysis", "Draft analysis",
     "Draft election analysis, unfinished.",
     "draft", None, None, 0, 0),
    (13, 2, 3, "old-news", "Old news",
     "An old story about databases.",
     "archived", None, Some("2020-01-01 00:00:00.000000"), 5, 0),
];

// (article, tag)
const TAGGINGS: &[(i64, i64)] = &[
    (1, 1),
    (2, 2),
    (3, 1),
    (4, 3),
    (4, 4),
    (5, 4),
    (5, 3),
    (6, 4),
    (7, 5),
    (8, 6),
    (9, 2),
    (9, 6),
    (10, 4),
    (10, 3),
    (2, 6),
    (13, 4),
];

// (article, number, diff json, created)
const REVISIONS: &[(i64, i32, &str, &str)] = &[
    (
        1,
        1,
        r#"{"title":{"from":"Election results","to":"Election results spark debate"}}"#,
        "2026-02-01 07:00:00.000000",
    ),
    (
        1,
        2,
        r#"{"status":{"from":"draft","to":"published"}}"#,
        "2026-02-01 08:00:00.000000",
    ),
    (
        3,
        1,
        r#"{"status":{"from":"draft","to":"published"},"views":{"from":0,"to":300}}"#,
        "2026-02-20 07:15:00.000000",
    ),
    (
        5,
        1,
        r#"{"body":{"from":"Postgres ships search.","to":"Postgres ships full text search with ranking, stemming and GIN indexes for fast queries on every database."}}"#,
        "2026-02-25 09:00:00.000000",
    ),
];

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
    for (id, slug, name) in SECTIONS {
        sqlx::query("INSERT INTO sections (id, slug, name) VALUES (?,?,?)")
            .bind(id)
            .bind(slug)
            .bind(name)
            .execute(&mut *tx)
            .await?;
    }
    for (id, name, handle, bio) in AUTHORS {
        sqlx::query("INSERT INTO authors (id, name, handle, bio) VALUES (?,?,?,?)")
            .bind(id)
            .bind(name)
            .bind(handle)
            .bind(bio)
            .execute(&mut *tx)
            .await?;
    }
    for (id, name) in TAGS {
        sqlx::query("INSERT INTO tags (id, name) VALUES (?,?)")
            .bind(id)
            .bind(name)
            .execute(&mut *tx)
            .await?;
    }
    for (id, sec, au, slug, title, body, status, pat, pubd, views, rev) in ARTICLES {
        sqlx::query("INSERT INTO articles (id, section_id, author_id, slug, title, body, status, publish_at, published_at, views, revision_no) VALUES (?,?,?,?,?,?,?,?,?,?,?)")
            .bind(id).bind(sec).bind(au).bind(slug).bind(title).bind(body).bind(status)
            .bind(pat).bind(pubd).bind(views).bind(rev).execute(&mut *tx).await?;
    }
    for (a, t) in TAGGINGS {
        sqlx::query("INSERT INTO taggings (article_id, tag_id) VALUES (?,?)")
            .bind(a)
            .bind(t)
            .execute(&mut *tx)
            .await?;
    }
    for (i, (a, n, diff, at)) in REVISIONS.iter().enumerate() {
        sqlx::query(
            "INSERT INTO revisions (id, article_id, number, diff, created_at) VALUES (?,?,?,?,?)",
        )
        .bind(i as i64 + 1)
        .bind(a)
        .bind(n)
        .bind(diff)
        .bind(at)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await
}
