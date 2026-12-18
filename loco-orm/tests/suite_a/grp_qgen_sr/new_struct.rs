//! `NewBook`: the plain-struct create shape `#[model]` generates.
#![allow(clippy::unwrap_used)]
use loco_orm::prelude::*;
use loco_orm::raw;

#[model(table_name = "ns_books")]
pub struct Book {
    pub id: Id<Book>,
    #[validate(presence)]
    pub title: String,
    pub subtitle: Option<String>,
    #[column(default)]
    pub pages: i32,
    #[param(skip)]
    pub owner_id: Option<i64>,
}

#[model(table_name = "ns_tags")]
pub struct Tag {
    pub id: Id<Tag>,
    pub name: String,
}

async fn db() -> Db {
    let db = Db::connect("sqlite::memory:").await.unwrap();
    raw::execute(
        "CREATE TABLE ns_books (id INTEGER PRIMARY KEY, title TEXT NOT NULL, subtitle TEXT, \
         pages INTEGER NOT NULL DEFAULT 7, owner_id INTEGER)",
    )
    .run().on(&db)
    .await
    .unwrap();
    raw::execute("CREATE TABLE ns_tags (id INTEGER PRIMARY KEY, name TEXT NOT NULL UNIQUE)")
        .run().on(&db)
        .await
        .unwrap();
    db
}

#[tokio::test]
async fn create_from_struct() {
    let db = db().await;
    let book = Book::create(
        NewBook {
            title: "Dune".into(),
            subtitle: Some("A novel".into()),
            ..Default::default()
        },
    ).on(&db)
    .await
    .unwrap();
    assert_eq!(book.title, "Dune");
    assert_eq!(book.subtitle.as_deref(), Some("A novel"));
    assert_eq!(book.pages, 7);
    let blank = NewBook {
        title: String::new(),
        ..Default::default()
    };
    assert!(blank.validate().is_err());
    assert!(Book::create(blank).on(&db).await.is_err());
    // The draft is a create shape too.
    let drafted = Book::create(Book::new().set(Book::title, "Emma")).on(&db)
        .await
        .unwrap();
    assert_eq!(drafted.title, "Emma");
}

#[tokio::test]
async fn deserializes_and_skips() {
    let json = r#"{"title":"Dune","pages":3,"owner_id":9}"#;
    let new: NewBook = serde_json::from_str(json).unwrap();
    assert_eq!(new.title, "Dune");
    assert_eq!(new.pages, Some(3));
    assert_eq!(new.owner_id, None);
    let missing = serde_json::from_str::<NewBook>(r#"{"pages":3}"#)
        .err()
        .unwrap();
    assert!(
        missing.to_string().contains("missing field `title`"),
        "{missing}"
    );
}

#[tokio::test]
async fn find_or_create_by_matches_given_fields() {
    let db = db().await;
    let first = Tag::find_or_create_by(
        NewTag {
            name: "rust".into(),
        },
    ).on(&db)
    .await
    .unwrap();
    let again = Tag::find_or_create_by(
        NewTag {
            name: "rust".into(),
        },
    ).on(&db)
    .await
    .unwrap();
    assert_eq!(first.id, again.id);
    let other = Tag::find_or_create_by(NewTag { name: "go".into() }).on(&db)
        .await
        .unwrap();
    assert_ne!(first.id, other.id);
    assert_eq!(Tag::query().count().on(&db).await.unwrap(), 2);
}

#[model(table_name = "ns_marks")]
pub struct Mark {
    pub id: Id<Mark>,
    pub note: Option<String>,
    #[polymorphic(Book, Tag)]
    pub markable: Option<Markable>,
}

#[tokio::test]
async fn generic_builder_sets_columns() {
    let db = db().await;
    raw::execute(
        "CREATE TABLE ns_marks (id INTEGER PRIMARY KEY, note TEXT, markable_type TEXT, \
         markable_id INTEGER)",
    )
    .run().on(&db)
    .await
    .unwrap();
    let book = Book::new()
        .set(Book::title, "Dune")
        .set(Book::subtitle, None)
        .create().on(&db)
        .await
        .unwrap();
    assert_eq!(
        (book.title.as_str(), book.subtitle.as_deref(), book.pages),
        ("Dune", None, 7)
    );
    // A NOT NULL column without a default that was never set is `Blank`, before any SQL.
    let missing = Book::new().set(Book::pages, 3);
    let errors = missing.validate().unwrap_err();
    assert!(errors.to_string().contains("title"), "{errors}");
    assert!(matches!(
        missing.create().on(&db).await,
        Err(loco_orm::Error::Validation(_))
    ));
    let mark = Mark::new()
        .set(Mark::note, "hi")
        .set(Mark::markable, Some(Markable::from(book.id)))
        .create().on(&db)
        .await
        .unwrap();
    assert_eq!(mark.note.as_deref(), Some("hi"));
    assert!(mark.markable.is_some());
    let cleared = Mark::new()
        .set(Mark::markable, None)
        .create().on(&db)
        .await
        .unwrap();
    assert!(cleared.markable.is_none());
    let from_struct = Mark::create(
        NewMark {
            note: None,
            markable: Some(Markable::from(book.id)),
        },
    ).on(&db)
    .await
    .unwrap();
    assert_eq!(from_struct.markable, Some(Markable::from(book.id)));
    let unset = Mark::create(NewMark::default()).on(&db).await.unwrap();
    assert!(unset.markable.is_none() && unset.note.is_none());
    let renamed = book
        .change()
        .set(Book::title, "Emma")
        .set(Book::subtitle, "x")
        .update().on(&db)
        .await
        .unwrap();
    assert_eq!(
        (renamed.title.as_str(), renamed.subtitle.as_deref()),
        ("Emma", Some("x"))
    );
}

#[db_enum]
#[derive(serde::Serialize, serde::Deserialize)]
pub enum Stage {
    InProgress,
    Done,
}

#[test]
fn db_enum_serializes_as_stored() {
    assert_eq!(
        serde_json::to_string(&Stage::InProgress).unwrap(),
        r#""in_progress""#
    );
    let read: Stage = serde_json::from_str(r#""done""#).unwrap();
    assert_eq!(read, Stage::Done);
}
