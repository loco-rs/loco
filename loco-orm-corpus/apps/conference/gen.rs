//! Conference seed over raw sqlx: two conferences, five tracks, ten talks, seven speakers, fifteen appearances,
//! six attendees, eight registrations, nine ratings.

#[path = "../seedvary.rs"]
mod seedvary;

use sqlx::{Connection, SqliteConnection};

const CONFS: &[(&str, &str, i32)] = &[("RustConf", "Portland", 2025), ("RubyConf", "Denver", 2025)];
/// (conference, name, level)
const TRACKS: &[(i64, &str, i32)] = &[
    (1, "Core", 1),
    (1, "Web", 2),
    (1, "Embedded", 3),
    (2, "Rails", 1),
    (2, "Tooling", 2),
];
/// (track, title, minutes, kind)
const TALKS: &[(i64, &str, i32, &str)] = &[
    (1, "Ownership Deep Dive", 60, "talk"),
    (1, "Keynote: Ten Years", 45, "keynote"),
    (1, "Async Workshop", 120, "workshop"),
    (2, "Axum in Anger", 40, "talk"),
    (2, "SQL without tears", 40, "talk"),
    (3, "Bare Metal", 30, "talk"),
    (3, "Drivers", 90, "workshop"),
    (4, "Zeitwerk", 40, "talk"),
    (4, "Keynote: Matz", 50, "keynote"),
    (4, "Arel Internals", 60, "talk"),
];
/// (name, country)
const SPEAKERS: &[(&str, &str)] = &[
    ("Ana", "BR"),
    ("Bo", "SE"),
    ("Cy", "US"),
    ("Di", "US"),
    ("Ed", "DE"),
    ("Fay", "US"),
    ("Gus", "SE"),
];
/// (talk, speaker, role)
const APPEARANCES: &[(i64, i64, &str)] = &[
    (1, 1, "lead"),
    (1, 2, "co"),
    (2, 1, "lead"),
    (3, 3, "lead"),
    (3, 4, "co"),
    (4, 2, "lead"),
    (5, 3, "lead"),
    (5, 5, "co"),
    (6, 7, "lead"),
    (7, 7, "lead"),
    (7, 2, "co"),
    (8, 4, "lead"),
    (9, 4, "lead"),
    (9, 3, "co"),
    (10, 5, "lead"),
];
const ATTENDEES: &[(&str, &str)] = &[
    ("Ivy", "US"),
    ("Jon", "SE"),
    ("Kim", "KR"),
    ("Lee", "US"),
    ("Mo", "EG"),
    ("Ned", "US"),
];
/// (conference, attendee, ticket, paid)
const REGS: &[(i64, i64, &str, i32)] = &[
    (1, 1, "standard", 300),
    (1, 2, "student", 100),
    (1, 3, "vip", 900),
    (1, 4, "standard", 300),
    (2, 1, "standard", 250),
    (2, 4, "vip", 800),
    (2, 5, "student", 80),
    (2, 6, "standard", 250),
];
/// (talk, attendee, score)
const RATINGS: &[(i64, i64, i32)] = &[
    (1, 1, 5),
    (1, 2, 4),
    (1, 3, 5),
    (2, 1, 3),
    (4, 2, 4),
    (4, 4, 2),
    (8, 1, 5),
    (8, 4, 4),
    (9, 5, 1),
];

pub async fn seed(url: &str, _scale: u32, _seed: u64) -> Result<(), sqlx::Error> {
    seed_base(url, _scale, _seed).await?;
    seedvary::vary_tables(
        url,
        &[
            "speakers",
            "appearances",
            "attendees",
            "registrations",
            "ratings",
        ],
    )
    .await
}

async fn seed_base(url: &str, _scale: u32, _seed: u64) -> Result<(), sqlx::Error> {
    let mut c = SqliteConnection::connect(url).await?;
    sqlx::query("PRAGMA foreign_keys = ON")
        .execute(&mut c)
        .await?;
    let mut tx = c.begin().await?;
    for (i, (n, city, y)) in CONFS.iter().enumerate() {
        sqlx::query("INSERT INTO conferences (id, name, city, year) VALUES (?,?,?,?)")
            .bind(i as i64 + 1)
            .bind(n)
            .bind(city)
            .bind(y)
            .execute(&mut *tx)
            .await?;
    }
    for (i, (cf, n, l)) in TRACKS.iter().enumerate() {
        sqlx::query("INSERT INTO tracks (id, conference_id, name, level) VALUES (?,?,?,?)")
            .bind(i as i64 + 1)
            .bind(cf)
            .bind(n)
            .bind(l)
            .execute(&mut *tx)
            .await?;
    }
    for (i, (t, n, m, k)) in TALKS.iter().enumerate() {
        sqlx::query("INSERT INTO talks (id, track_id, title, minutes, kind) VALUES (?,?,?,?,?)")
            .bind(i as i64 + 1)
            .bind(t)
            .bind(n)
            .bind(m)
            .bind(k)
            .execute(&mut *tx)
            .await?;
    }
    for (i, (n, co)) in SPEAKERS.iter().enumerate() {
        sqlx::query("INSERT INTO speakers (id, name, country) VALUES (?,?,?)")
            .bind(i as i64 + 1)
            .bind(n)
            .bind(co)
            .execute(&mut *tx)
            .await?;
    }
    for (i, (t, s, r)) in APPEARANCES.iter().enumerate() {
        sqlx::query("INSERT INTO appearances (id, talk_id, speaker_id, role) VALUES (?,?,?,?)")
            .bind(i as i64 + 1)
            .bind(t)
            .bind(s)
            .bind(r)
            .execute(&mut *tx)
            .await?;
    }
    for (i, (n, co)) in ATTENDEES.iter().enumerate() {
        sqlx::query("INSERT INTO attendees (id, name, country) VALUES (?,?,?)")
            .bind(i as i64 + 1)
            .bind(n)
            .bind(co)
            .execute(&mut *tx)
            .await?;
    }
    for (i, (cf, a, t, p)) in REGS.iter().enumerate() {
        sqlx::query("INSERT INTO registrations (id, conference_id, attendee_id, ticket, paid) VALUES (?,?,?,?,?)")
            .bind(i as i64 + 1).bind(cf).bind(a).bind(t).bind(p).execute(&mut *tx).await?;
    }
    for (i, (t, a, s)) in RATINGS.iter().enumerate() {
        sqlx::query("INSERT INTO ratings (id, talk_id, attendee_id, score) VALUES (?,?,?,?)")
            .bind(i as i64 + 1)
            .bind(t)
            .bind(a)
            .bind(s)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(())
}
