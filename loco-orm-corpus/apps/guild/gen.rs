//! Guild seed over raw sqlx (D1841): three guilds (one empty), nine members with a mentor tree, six skills
//! (one unused), a habtm table, six quests, assignments across guilds, badges and crests.

#[path = "../seedvary.rs"]
mod seedvary;

use sqlx::{Connection, SqliteConnection};

const GUILDS: &[(&str, i32)] = &[
    ("Ironclad", 1990),
    ("Moonweavers", 2005),
    ("Emptyhall", 2020),
];
/// (guild, mentor, name, rank)
const MEMBERS: &[(i64, Option<i64>, &str, i32)] = &[
    (1, None, "Aldric", 5),
    (1, Some(1), "Brenna", 3),
    (1, Some(1), "Cedric", 2),
    (1, Some(2), "Dara", 1),
    (2, None, "Elio", 4),
    (2, Some(5), "Fenn", 3),
    (2, Some(5), "Gita", 1),
    (2, Some(6), "Hobb", 1),
    (1, None, "Ivo", 1),
];
/// (name, tier)
const SKILLS: &[(&str, i32)] = &[
    ("smithing", 1),
    ("weaving", 1),
    ("alchemy", 2),
    ("archery", 2),
    ("runes", 3),
    ("falconry", 3),
];
/// (member, skill)
const MEMBER_SKILLS: &[(i64, i64)] = &[
    (1, 1),
    (1, 3),
    (1, 5),
    (2, 1),
    (2, 4),
    (3, 2),
    (4, 1),
    (5, 2),
    (5, 5),
    (6, 3),
    (6, 2),
    (7, 4),
    (8, 2),
    (8, 3),
];
/// (guild, title, reward, status)
const QUESTS: &[(i64, &str, i32, &str)] = &[
    (1, "Dragon", 500, "open"),
    (1, "Wolves", 100, "done"),
    (2, "Moon Silk", 300, "open"),
    (2, "Lost Ring", 50, "open"),
    (1, "Siege", 900, "open"),
    (3, "Idle", 10, "open"),
];
/// (member, quest, hours)
const ASSIGNMENTS: &[(i64, i64, i32)] = &[
    (1, 1, 10),
    (2, 1, 8),
    (2, 2, 3),
    (3, 2, 4),
    (4, 2, 2),
    (1, 2, 5),
    (5, 3, 7),
    (6, 3, 6),
    (6, 4, 2),
    (7, 4, 3),
    (8, 3, 1),
    (5, 4, 9),
    (4, 3, 1),
];
/// (member, title)
const BADGES: &[(i64, &str)] = &[(1, "Gold"), (2, "Silver"), (5, "Gold"), (6, "Bronze")];
/// (badge, motto)
const CRESTS: &[(i64, &str)] = &[(1, "Forge and Flame"), (3, "Moonrise")];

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
    for (i, (n, f)) in GUILDS.iter().enumerate() {
        sqlx::query("INSERT INTO guilds (id, name, founded) VALUES (?,?,?)")
            .bind(i as i64 + 1)
            .bind(n)
            .bind(f)
            .execute(&mut *tx)
            .await?;
    }
    for (i, (g, m, n, r)) in MEMBERS.iter().enumerate() {
        sqlx::query("INSERT INTO members (id, guild_id, mentor_id, name, rank) VALUES (?,?,?,?,?)")
            .bind(i as i64 + 1)
            .bind(g)
            .bind(m)
            .bind(n)
            .bind(r)
            .execute(&mut *tx)
            .await?;
    }
    for (i, (n, t)) in SKILLS.iter().enumerate() {
        sqlx::query("INSERT INTO skills (id, name, tier) VALUES (?,?,?)")
            .bind(i as i64 + 1)
            .bind(n)
            .bind(t)
            .execute(&mut *tx)
            .await?;
    }
    for (m, s) in MEMBER_SKILLS {
        sqlx::query("INSERT INTO members_skills (member_id, skill_id) VALUES (?,?)")
            .bind(m)
            .bind(s)
            .execute(&mut *tx)
            .await?;
    }
    for (i, (g, t, r, s)) in QUESTS.iter().enumerate() {
        sqlx::query("INSERT INTO quests (id, guild_id, title, reward, status) VALUES (?,?,?,?,?)")
            .bind(i as i64 + 1)
            .bind(g)
            .bind(t)
            .bind(r)
            .bind(s)
            .execute(&mut *tx)
            .await?;
    }
    for (i, (m, q, h)) in ASSIGNMENTS.iter().enumerate() {
        sqlx::query("INSERT INTO assignments (id, member_id, quest_id, hours) VALUES (?,?,?,?)")
            .bind(i as i64 + 1)
            .bind(m)
            .bind(q)
            .bind(h)
            .execute(&mut *tx)
            .await?;
    }
    for (i, (m, t)) in BADGES.iter().enumerate() {
        sqlx::query("INSERT INTO badges (id, member_id, title) VALUES (?,?,?)")
            .bind(i as i64 + 1)
            .bind(m)
            .bind(t)
            .execute(&mut *tx)
            .await?;
    }
    for (i, (b, m)) in CRESTS.iter().enumerate() {
        sqlx::query("INSERT INTO crests (id, badge_id, motto) VALUES (?,?,?)")
            .bind(i as i64 + 1)
            .bind(b)
            .bind(m)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await
}
