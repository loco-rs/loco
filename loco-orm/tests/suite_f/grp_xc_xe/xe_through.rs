//! `has_many :through` as Rails (unit XE, D1929): `create` through a scoped relation fills the new target from the scope
//! (`has_many :vips, -> { where(vip: true) }, through: ..` builds a vip), `delete` / `clear` of join rows nothing watches is one
//! `DELETE` and no read of the rows first (`delete_all`), and the `source_type` test sits in the `ON` of the join to the through
//! table, so `where.missing` over it does not see the other types' rows (`LEFT JOIN taggings ON taggings.taggable_type = 'Video'
//! AND ..`). Corpus `throughx` diffs 14 steps against `ActiveRecord`. SQLite always, Postgres when `ORM_PG_URL` is set.

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use std::sync::Mutex;

use loco_orm::prelude::*;
use loco_orm::raw;

static VERBS: Mutex<Vec<String>> = Mutex::new(Vec::new());

#[model(table_name = "xe_th_doctors")]
#[has_many(appointments: Appointment)]
#[has_many(vips: Patient, through = appointments, source = patient, scope = |q| q.filter(Patient::vip.eq(true)))]
#[has_many(patients: Patient, through = appointments, source = patient)]
pub struct Doctor {
    pub id: Id<Doctor>,
    pub name: String,
}

#[model(table_name = "xe_th_patients")]
pub struct Patient {
    pub id: Id<Patient>,
    pub name: String,
    #[column(default, initial = no)]
    pub vip: bool,
}

const fn no() -> bool {
    false
}

#[model(table_name = "xe_th_appointments")]
#[belongs_to(doctor: Doctor)]
#[belongs_to(patient: Patient)]
pub struct Appointment {
    pub id: Id<Appointment>,
    pub doctor_id: Id<Doctor>,
    pub patient_id: Id<Patient>,
}

#[model(table_name = "xe_th_tags")]
#[has_many(taggings: Tagging)]
#[has_many(videos: Video, through = taggings, source = taggable, source_type = Video)]
pub struct Tag {
    pub id: Id<Tag>,
    pub name: String,
}

#[model(table_name = "xe_th_videos")]
pub struct Video {
    pub id: Id<Video>,
    pub title: String,
}

#[model(table_name = "xe_th_posts")]
pub struct Post {
    pub id: Id<Post>,
    pub title: String,
}

#[model(table_name = "xe_th_taggings")]
#[belongs_to(tag: Tag)]
pub struct Tagging {
    pub id: Id<Tagging>,
    pub tag_id: Id<Tag>,
    #[polymorphic(Post, Video)]
    pub taggable: TaggingTaggable,
}

const SQLITE_DDL: [&str; 7] = [
    "CREATE TABLE xe_th_doctors (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
    "CREATE TABLE xe_th_patients (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL, vip INTEGER NOT NULL DEFAULT 0)",
    "CREATE TABLE xe_th_appointments (id INTEGER PRIMARY KEY AUTOINCREMENT, doctor_id INTEGER NOT NULL, patient_id INTEGER NOT NULL)",
    "CREATE TABLE xe_th_tags (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
    "CREATE TABLE xe_th_videos (id INTEGER PRIMARY KEY AUTOINCREMENT, title TEXT NOT NULL)",
    "CREATE TABLE xe_th_posts (id INTEGER PRIMARY KEY AUTOINCREMENT, title TEXT NOT NULL)",
    "CREATE TABLE xe_th_taggings (id INTEGER PRIMARY KEY AUTOINCREMENT, tag_id INTEGER NOT NULL, taggable_type TEXT NOT NULL, taggable_id INTEGER NOT NULL)",
];
const POSTGRES_DDL: [&str; 14] = [
    "DROP TABLE IF EXISTS xe_th_doctors",
    "DROP TABLE IF EXISTS xe_th_patients",
    "DROP TABLE IF EXISTS xe_th_appointments",
    "DROP TABLE IF EXISTS xe_th_tags",
    "DROP TABLE IF EXISTS xe_th_videos",
    "DROP TABLE IF EXISTS xe_th_posts",
    "DROP TABLE IF EXISTS xe_th_taggings",
    "CREATE TABLE xe_th_doctors (id bigserial PRIMARY KEY, name text NOT NULL)",
    "CREATE TABLE xe_th_patients (id bigserial PRIMARY KEY, name text NOT NULL, vip boolean NOT NULL DEFAULT false)",
    "CREATE TABLE xe_th_appointments (id bigserial PRIMARY KEY, doctor_id bigint NOT NULL, patient_id bigint NOT NULL)",
    "CREATE TABLE xe_th_tags (id bigserial PRIMARY KEY, name text NOT NULL)",
    "CREATE TABLE xe_th_videos (id bigserial PRIMARY KEY, title text NOT NULL)",
    "CREATE TABLE xe_th_posts (id bigserial PRIMARY KEY, title text NOT NULL)",
    "CREATE TABLE xe_th_taggings (id bigserial PRIMARY KEY, tag_id bigint NOT NULL, taggable_type text NOT NULL, taggable_id bigint NOT NULL)",
];

fn take() -> Vec<String> {
    std::mem::take(&mut *VERBS.lock().unwrap())
}

async fn run(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    db.on_statement(|event| {
        let verb = event
            .sql()
            .split_whitespace()
            .next()
            .unwrap_or("")
            .to_uppercase();
        if matches!(verb.as_str(), "SELECT" | "INSERT" | "UPDATE" | "DELETE") {
            VERBS.lock().unwrap().push(verb);
        }
    });
    let house = Doctor::new()
        .set(Doctor::name, "House")
        .create()
        .on(db)
        .await?;
    let ann = Patient::new()
        .set(Patient::name, "Ann")
        .set(Patient::vip, true)
        .create()
        .on(db)
        .await?;
    let bob = Patient::new()
        .set(Patient::name, "Bob")
        .create()
        .on(db)
        .await?;

    // `create` through a scoped relation: the scope's equality fills the new target (`vip` is still its default).
    let hal = house
        .assoc(Doctor::vips)
        .create(Patient::new().set(Patient::name, "Hal"))
        .on(db)
        .await?;
    assert!(hal.vip);
    let plain = house
        .assoc(Doctor::patients)
        .create(Patient::new().set(Patient::name, "Ivy"))
        .on(db)
        .await?;
    assert!(!plain.vip);

    // `delete` and `clear` of join rows nothing watches are one DELETE, with no read of them first.
    house.assoc(Doctor::patients).push(&ann).on(db).await?;
    house.assoc(Doctor::patients).push(&ann).on(db).await?;
    house.assoc(Doctor::patients).push(&bob).on(db).await?;
    take();
    house.assoc(Doctor::patients).delete(&ann).on(db).await?;
    assert_eq!(take(), ["DELETE"]);
    assert_eq!(
        Appointment::filter(Appointment::patient_id.eq(ann.id))
            .count()
            .on(db)
            .await?,
        0
    );
    take();
    house.assoc(Doctor::patients).clear().on(db).await?;
    assert_eq!(take(), ["DELETE"]);
    assert_eq!(Appointment::query().count().on(db).await?, 0);

    // `source_type`: the type test is in the join to the through table, so a tag with only post taggings is missing videos,
    // and one with a video tagging is not.
    let rust = Tag::new().set(Tag::name, "rust").create().on(db).await?;
    let sql = Tag::new().set(Tag::name, "sql").create().on(db).await?;
    let post = Post::new().set(Post::title, "p").create().on(db).await?;
    let clip = Video::new().set(Video::title, "v").create().on(db).await?;
    Tagging::new()
        .set(Tagging::tag_id, rust.id)
        .set(Tagging::taggable, TaggingTaggable::from(post.id))
        .create()
        .on(db)
        .await?;
    Tagging::new()
        .set(Tagging::tag_id, rust.id)
        .set(Tagging::taggable, TaggingTaggable::from(clip.id))
        .create()
        .on(db)
        .await?;
    Tagging::new()
        .set(Tagging::tag_id, sql.id)
        .set(Tagging::taggable, TaggingTaggable::from(post.id))
        .create()
        .on(db)
        .await?;
    let missing: Vec<String> = Tag::filter(Tag::videos.missing())
        .order(Tag::id)
        .select(Tag::name)
        .all()
        .on(db)
        .await?;
    // Rails: LEFT JOIN taggings ON taggable_type = 'Video' ..: only `sql` has no video tagging at all.
    assert_eq!(missing, ["sql"]);
    Ok(())
}

#[tokio::test]
async fn through_writes_and_source_type() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    run(&db, &SQLITE_DDL).await?;
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("xe_through: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    run(&db, &POSTGRES_DDL).await?;
    for t in [
        "doctors",
        "patients",
        "appointments",
        "tags",
        "videos",
        "posts",
        "taggings",
    ] {
        raw::execute(&format!("DROP TABLE xe_th_{t}"))
            .run()
            .on(&db)
            .await?;
    }
    Ok(())
}
