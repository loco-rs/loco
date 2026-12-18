//! `BookChanges`: the plain-struct update shape `#[model]` generates.
#![allow(clippy::unwrap_used)]
use loco_orm::prelude::*;
use loco_orm::raw;

#[model(table_name = "cs_books")]
pub struct Book {
    pub id: Id<Book>,
    #[validate(presence)]
    pub title: String,
    pub subtitle: Option<String>,
    pub pages: i32,
    #[param(skip)]
    pub owner_id: Option<i64>,
}

async fn db() -> Db {
    let db = Db::connect("sqlite::memory:").await.unwrap();
    raw::execute(
        "CREATE TABLE cs_books (id INTEGER PRIMARY KEY, title TEXT NOT NULL, subtitle TEXT, \
         pages INTEGER NOT NULL, owner_id INTEGER)",
    )
    .run().on(&db)
    .await
    .unwrap();
    db
}

async fn dune(db: &Db) -> Book {
    let new = NewBook {
        title: "Dune".into(),
        subtitle: Some("A novel".into()),
        pages: 412,
        ..Default::default()
    };
    Book::create(new).on(db).await.unwrap()
}

#[tokio::test]
async fn update_sets_only_given_columns() {
    let db = db().await;
    let book = dune(&db).await;
    let book = book
        .update(
            BookChanges {
                title: Some("Dune Messiah".into()),
                ..Default::default()
            },
        ).on(&db)
        .await
        .unwrap();
    assert_eq!((book.title.as_str(), book.pages), ("Dune Messiah", 412));
    assert_eq!(book.subtitle.as_deref(), Some("A novel"));
    let stored = Book::find(book.id).on(&db).await.unwrap();
    assert_eq!(stored.title, "Dune Messiah");
    // `Some(None)` writes NULL.
    let book = book
        .update(
            BookChanges {
                subtitle: Some(None),
                ..Default::default()
            },
        ).on(&db)
        .await
        .unwrap();
    assert_eq!(book.subtitle, None);
    assert_eq!(Book::find(book.id).on(&db).await.unwrap().subtitle, None);
}

#[tokio::test]
async fn update_validates() {
    let db = db().await;
    let book = dune(&db).await;
    let blank = BookChanges {
        title: Some(String::new()),
        ..Default::default()
    };
    assert!(book.update(blank).on(&db).await.is_err());
    assert_eq!(Book::find(book.id).on(&db).await.unwrap().title, "Dune");
}

#[tokio::test]
async fn deserializes_patch_params() {
    let changes: BookChanges = serde_json::from_str(r#"{"pages":500,"owner_id":3}"#).unwrap();
    assert_eq!(changes.pages, Some(500));
    assert_eq!(changes.owner_id, None);
    assert_eq!(changes.title, None);
    // A given null clears a nullable column; form text reads as a number.
    let changes: BookChanges = serde_json::from_str(r#"{"subtitle":null,"pages":"7"}"#).unwrap();
    assert_eq!(changes.subtitle, Some(None));
    assert_eq!(changes.pages, Some(7));
    let bad = serde_json::from_str::<BookChanges>(r#"{"pages":"many"}"#)
        .err()
        .unwrap();
    assert!(bad.to_string().starts_with("pages: "), "{bad}");
}
