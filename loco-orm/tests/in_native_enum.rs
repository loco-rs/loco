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

#[model(table = "in_moods")]
pub struct Person {
    pub id: Id<Person>,
    pub mood: Mood,
    pub later: Option<Mood>,
}

async fn exercise(db: &Db) {
    let a = Person::new().mood(Mood::Happy).create(db).await.unwrap();
    let b = Person::new()
        .mood(Mood::Sad)
        .later(Some(Mood::Happy))
        .create(db)
        .await
        .unwrap();
    let found = Person::find(b.id, db).await.unwrap();
    assert_eq!(found.mood, Mood::Sad);
    assert_eq!(found.later, Some(Mood::Happy));
    assert_eq!(Person::find(a.id, db).await.unwrap().later, None);

    let sad = Person::filter(Person::mood.eq(Mood::Sad))
        .all(db)
        .await
        .unwrap();
    assert_eq!(sad.len(), 1);
    let either = Person::filter(Person::mood.in_list([Mood::Happy, Mood::Sad]))
        .all(db)
        .await
        .unwrap();
    assert_eq!(either.len(), 2);
}

#[tokio::test]
async fn postgres_native_enum() {
    let Ok(url) = std::env::var("ORM_PG_URL") else {
        return;
    };
    let db = Db::connect(&url).await.unwrap();
    for sql in [
        "DROP TABLE IF EXISTS in_moods",
        "DROP TYPE IF EXISTS in_mood",
        "CREATE TYPE in_mood AS ENUM ('happy', 'sad')",
        "CREATE TABLE in_moods (id bigserial PRIMARY KEY, mood in_mood NOT NULL, later in_mood)",
    ] {
        raw::execute(sql).run(&db).await.unwrap();
    }
    exercise(&db).await;
    raw::execute("DROP TABLE in_moods").run(&db).await.unwrap();
    raw::execute("DROP TYPE in_mood").run(&db).await.unwrap();
}

#[tokio::test]
async fn sqlite_stores_text() {
    let db = Db::connect("sqlite::memory:").await.unwrap();
    raw::execute("CREATE TABLE in_moods (id integer PRIMARY KEY, mood text NOT NULL, later text)")
        .run(&db)
        .await
        .unwrap();
    exercise(&db).await;
}
