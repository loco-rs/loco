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
    .run(&db)
    .await
    .unwrap();
    raw::execute("CREATE TABLE ns_tags (id INTEGER PRIMARY KEY, name TEXT NOT NULL UNIQUE)")
        .run(&db)
        .await
        .unwrap();
    db
}

#[tokio::test]
async fn create_from_struct() {
    let db = db().await;
    let book = Book::create(
        &db,
        NewBook {
            title: "Dune".into(),
            subtitle: Some("A novel".into()),
            ..Default::default()
        },
    )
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
    assert!(Book::create(&db, blank).await.is_err());
    // The draft is a create shape too.
    let drafted = Book::create(&db, Book::new().title("Emma")).await.unwrap();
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
        &db,
        NewTag {
            name: "rust".into(),
        },
    )
    .await
    .unwrap();
    let again = Tag::find_or_create_by(
        &db,
        NewTag {
            name: "rust".into(),
        },
    )
    .await
    .unwrap();
    assert_eq!(first.id, again.id);
    let other = Tag::find_or_create_by(&db, NewTag { name: "go".into() })
        .await
        .unwrap();
    assert_ne!(first.id, other.id);
    assert_eq!(Tag::query().count(&db).await.unwrap(), 2);
}
