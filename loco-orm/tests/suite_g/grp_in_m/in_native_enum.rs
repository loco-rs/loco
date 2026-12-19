//! D782: `#[db_enum(native = "type")]` over a PostgreSQL `CREATE TYPE .. AS ENUM`: writes cast to
//! the type, reads decode the label, and `where`/`in` filters bind it; SQLite stores text.
#![allow(clippy::unwrap_used, clippy::panic)]

use loco_orm::prelude::*;
use loco_orm::raw;

#[db_enum(native = "in_mood")]
pub enum Mood {
    Happy,
    Sad,
}

/// The array test has its own type so it can run in parallel with the scalar one.
#[db_enum(native = "in_mood_set")]
pub enum SetMood {
    Happy,
    Sad,
}

#[model(table_name = "in_moods")]
pub struct Person {
    pub id: Id<Person>,
    pub mood: Mood,
    pub later: Option<Mood>,
}

async fn exercise(db: &Db) {
    let a = Person::new()
        .set(Person::mood, Mood::Happy)
        .create()
        .on(db)
        .await
        .unwrap();
    let b = Person::new()
        .set(Person::mood, Mood::Sad)
        .set(Person::later, Some(Mood::Happy))
        .create()
        .on(db)
        .await
        .unwrap();
    let found = Person::find(b.id).on(db).await.unwrap();
    assert_eq!(found.mood, Mood::Sad);
    assert_eq!(found.later, Some(Mood::Happy));
    assert_eq!(Person::find(a.id).on(db).await.unwrap().later, None);

    let sad = Person::filter(Person::mood.eq(Mood::Sad))
        .all()
        .on(db)
        .await
        .unwrap();
    assert_eq!(sad.len(), 1);
    let either = Person::filter(Person::mood.in_list([Mood::Happy, Mood::Sad]))
        .all()
        .on(db)
        .await
        .unwrap();
    assert_eq!(either.len(), 2);
}

#[tokio::test]
async fn postgres_native_enum() {
    let Ok(url) = crate::common::pg_url() else {
        return;
    };
    let db = Db::connect(&url).await.unwrap();
    for sql in [
        "DROP TABLE IF EXISTS in_moods",
        "DROP TYPE IF EXISTS in_mood CASCADE",
        "CREATE TYPE in_mood AS ENUM ('happy', 'sad')",
        "CREATE TABLE in_moods (id bigserial PRIMARY KEY, mood in_mood NOT NULL, later in_mood)",
    ] {
        raw::execute(sql).run().on(&db).await.unwrap();
    }
    exercise(&db).await;
    raw::execute("DROP TABLE in_moods")
        .run()
        .on(&db)
        .await
        .unwrap();
    raw::execute("DROP TYPE in_mood CASCADE")
        .run()
        .on(&db)
        .await
        .unwrap();
}

#[tokio::test]
async fn sqlite_stores_text() {
    let db = Db::connect("sqlite::memory:").await.unwrap();
    raw::execute("CREATE TABLE in_moods (id integer PRIMARY KEY, mood text NOT NULL, later text)")
        .run()
        .on(&db)
        .await
        .unwrap();
    exercise(&db).await;
}

#[db_enum(native = "in_mood_arr")]
#[allow(dead_code)]
pub enum ArrMood {
    Happy,
    Sad,
}

#[model(table_name = "in_mood_sets")]
pub struct MoodSet {
    pub id: Id<MoodSet>,
    pub moods: Vec<SetMood>,
    pub gaps: Vec<Option<SetMood>>,
}

#[tokio::test]
async fn postgres_native_enum_arrays() {
    let Ok(url) = crate::common::pg_url() else {
        return;
    };
    let db = Db::connect(&url).await.unwrap();
    for sql in [
        "DROP TABLE IF EXISTS in_mood_sets",
        "DROP TYPE IF EXISTS in_mood_set CASCADE",
        "CREATE TYPE in_mood_set AS ENUM ('happy', 'sad')",
        "CREATE TABLE in_mood_sets (id bigserial PRIMARY KEY, moods in_mood_set[] NOT NULL, \
         gaps in_mood_set[] NOT NULL)",
    ] {
        raw::execute(sql).run().on(&db).await.unwrap();
    }
    let row = MoodSet::new()
        .set(MoodSet::moods, vec![SetMood::Sad, SetMood::Happy])
        .set(MoodSet::gaps, vec![Some(SetMood::Happy), None])
        .create()
        .on(&db)
        .await
        .unwrap();
    let found = MoodSet::find(row.id).on(&db).await.unwrap();
    assert_eq!(found.moods, vec![SetMood::Sad, SetMood::Happy]);
    assert_eq!(found.gaps, vec![Some(SetMood::Happy), None]);
    let empty = MoodSet::new()
        .set(MoodSet::moods, vec![])
        .set(MoodSet::gaps, vec![])
        .create()
        .on(&db)
        .await
        .unwrap();
    assert!(MoodSet::find(empty.id)
        .on(&db)
        .await
        .unwrap()
        .moods
        .is_empty());
    // D784: the array operators bind the values under the enum array cast.
    let sad_only = MoodSet::new()
        .set(MoodSet::moods, vec![SetMood::Sad])
        .set(MoodSet::gaps, vec![])
        .create()
        .on(&db)
        .await
        .unwrap();
    let ids = |rows: Vec<MoodSet>| {
        let mut ids: Vec<_> = rows.into_iter().map(|r| r.id).collect();
        ids.sort();
        ids
    };
    let mut both = vec![row.id, sad_only.id];
    both.sort();
    let contains = MoodSet::filter(MoodSet::moods.contains(vec![SetMood::Sad]))
        .all()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(ids(contains), both);
    let strict = MoodSet::filter(MoodSet::moods.contains(vec![SetMood::Sad, SetMood::Happy]))
        .all()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(ids(strict), vec![row.id]);
    let overlap = MoodSet::filter(MoodSet::moods.overlaps(vec![SetMood::Happy]))
        .all()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(ids(overlap), vec![row.id]);
    let any = MoodSet::filter(MoodSet::moods.any(SetMood::Happy))
        .all()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(ids(any), vec![row.id]);
    raw::execute("DROP TABLE in_mood_sets")
        .run()
        .on(&db)
        .await
        .unwrap();
    raw::execute("DROP TYPE in_mood_set")
        .run()
        .on(&db)
        .await
        .unwrap();
}
