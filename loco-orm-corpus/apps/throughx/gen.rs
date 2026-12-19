//! Throughx seed over raw sqlx: three doctors, six patients (two vip), nine appointments (one patient seen twice by a doctor),
//! two countries, four cities, seven people, eight pets, three tags on three posts and two videos.

#[path = "../seedvary.rs"]
mod seedvary;

use sqlx::{Connection, SqliteConnection};

const DOCTORS: &[&str] = &["House", "Grey", "Who"];
/// (name, vip)
const PATIENTS: &[(&str, bool)] = &[
    ("Ann", true),
    ("Bob", false),
    ("Cat", false),
    ("Dan", true),
    ("Eve", false),
    ("Fay", false),
];
/// (doctor, patient, status, fee)
const APPOINTMENTS: &[(i64, i64, &str, i32)] = &[
    (1, 1, "confirmed", 100),
    (1, 1, "done", 80),
    (1, 2, "pending", 50),
    (1, 3, "confirmed", 70),
    (2, 3, "done", 60),
    (2, 4, "confirmed", 120),
    (2, 5, "pending", 40),
    (3, 1, "confirmed", 90),
    (3, 4, "done", 30),
];
const COUNTRIES: &[&str] = &["Norway", "Chile"];
/// (country, name)
const CITIES: &[(i64, &str)] = &[(1, "Oslo"), (1, "Bergen"), (2, "Lima"), (2, "Quito")];
/// (city, name)
const PEOPLE: &[(i64, &str)] = &[
    (1, "Ola"),
    (1, "Per"),
    (2, "Kari"),
    (3, "Rosa"),
    (3, "Luis"),
    (4, "Ines"),
    (2, "Lars"),
];
/// (person, name, kind)
const PETS: &[(i64, &str, &str)] = &[
    (1, "Rex", "dog"),
    (1, "Tom", "cat"),
    (2, "Fido", "dog"),
    (4, "Kiwi", "bird"),
    (4, "Pepe", "dog"),
    (5, "Misu", "cat"),
    (6, "Coco", "bird"),
    (3, "Odin", "cat"),
];
const TAGS: &[&str] = &["rust", "ruby", "sql"];
const POSTS: &[&str] = &["Intro", "Deep dive", "Notes"];
const VIDEOS: &[&str] = &["Talk", "Demo"];
/// (tag, type, id)
const TAGGINGS: &[(i64, &str, i64)] = &[
    (1, "Post", 1),
    (1, "Post", 2),
    (1, "Video", 1),
    (2, "Post", 1),
    (2, "Video", 2),
    (3, "Post", 3),
    (3, "Video", 1),
];

pub async fn seed(url: &str, _scale: u32, _seed: u64) -> Result<(), sqlx::Error> {
    seed_base(url, _scale, _seed).await?;
    seedvary::vary_tables(
        url,
        &[
            "doctors",
            "patients",
            "countries",
            "cities",
            "people",
            "pets",
            "tags",
            "posts",
            "videos",
            "taggings",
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
    for (i, n) in DOCTORS.iter().enumerate() {
        sqlx::query("INSERT INTO doctors (id, name) VALUES (?,?)")
            .bind(i as i64 + 1)
            .bind(n)
            .execute(&mut *tx)
            .await?;
    }
    for (i, (n, v)) in PATIENTS.iter().enumerate() {
        sqlx::query("INSERT INTO patients (id, name, vip) VALUES (?,?,?)")
            .bind(i as i64 + 1)
            .bind(n)
            .bind(v)
            .execute(&mut *tx)
            .await?;
    }
    for (i, (d, p, s, f)) in APPOINTMENTS.iter().enumerate() {
        sqlx::query(
            "INSERT INTO appointments (id, doctor_id, patient_id, status, fee) VALUES (?,?,?,?,?)",
        )
        .bind(i as i64 + 1)
        .bind(d)
        .bind(p)
        .bind(s)
        .bind(f)
        .execute(&mut *tx)
        .await?;
    }
    for (i, n) in COUNTRIES.iter().enumerate() {
        sqlx::query("INSERT INTO countries (id, name) VALUES (?,?)")
            .bind(i as i64 + 1)
            .bind(n)
            .execute(&mut *tx)
            .await?;
    }
    for (i, (c, n)) in CITIES.iter().enumerate() {
        sqlx::query("INSERT INTO cities (id, country_id, name) VALUES (?,?,?)")
            .bind(i as i64 + 1)
            .bind(c)
            .bind(n)
            .execute(&mut *tx)
            .await?;
    }
    for (i, (c, n)) in PEOPLE.iter().enumerate() {
        sqlx::query("INSERT INTO people (id, city_id, name) VALUES (?,?,?)")
            .bind(i as i64 + 1)
            .bind(c)
            .bind(n)
            .execute(&mut *tx)
            .await?;
    }
    for (i, (p, n, k)) in PETS.iter().enumerate() {
        sqlx::query("INSERT INTO pets (id, person_id, name, kind) VALUES (?,?,?,?)")
            .bind(i as i64 + 1)
            .bind(p)
            .bind(n)
            .bind(k)
            .execute(&mut *tx)
            .await?;
    }
    for (i, n) in TAGS.iter().enumerate() {
        sqlx::query("INSERT INTO tags (id, name) VALUES (?,?)")
            .bind(i as i64 + 1)
            .bind(n)
            .execute(&mut *tx)
            .await?;
    }
    for (i, n) in POSTS.iter().enumerate() {
        sqlx::query("INSERT INTO posts (id, title) VALUES (?,?)")
            .bind(i as i64 + 1)
            .bind(n)
            .execute(&mut *tx)
            .await?;
    }
    for (i, n) in VIDEOS.iter().enumerate() {
        sqlx::query("INSERT INTO videos (id, title) VALUES (?,?)")
            .bind(i as i64 + 1)
            .bind(n)
            .execute(&mut *tx)
            .await?;
    }
    for (i, (t, ty, id)) in TAGGINGS.iter().enumerate() {
        sqlx::query(
            "INSERT INTO taggings (id, tag_id, taggable_type, taggable_id) VALUES (?,?,?,?)",
        )
        .bind(i as i64 + 1)
        .bind(t)
        .bind(ty)
        .bind(id)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(())
}
