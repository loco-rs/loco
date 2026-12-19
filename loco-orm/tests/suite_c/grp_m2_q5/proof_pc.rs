//! Proof PC (PLAN §3): a polymorphic reference is a closed enum. The field holds
//! "which model and which key" (`Subject`), a preload yields "which record"
//! (`SubjectRecord`), and a `match` over either is exhaustive.
//!
//! Primary design: `#[polymorphic(A, B)]` on a field generates both enums and a loader
//! that sends one statement per target model.

// Tests fail by panicking.
#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines,
    clippy::type_complexity
)]

use loco_orm::prelude::*;
use loco_orm::raw;

#[model]
pub struct Article {
    pub id: Id<Article>,
    pub title: String,
}

#[model]
pub struct Photo {
    pub id: Id<Photo>,
    pub url: String,
}

#[model]
#[belongs_to(author: Author)]
pub struct Note {
    pub id: Id<Note>,
    pub author_id: Id<Author>,
    pub body: String,
    #[polymorphic(Article, Photo)]
    pub subject: Subject,
}

#[model]
#[has_many(notes: Note)]
pub struct Author {
    pub id: Id<Author>,
    pub name: String,
}

async fn setup() -> Result<(Db, Article, Photo)> {
    let db = Db::connect("sqlite::memory:").await?;
    // TODO(spec §10): replace with migrations once the schema builder exists.
    for ddl in [
        "CREATE TABLE articles (id INTEGER PRIMARY KEY AUTOINCREMENT, title TEXT NOT NULL)",
        "CREATE TABLE photos (id INTEGER PRIMARY KEY AUTOINCREMENT, url TEXT NOT NULL)",
        "CREATE TABLE authors (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
        "CREATE TABLE notes (id INTEGER PRIMARY KEY AUTOINCREMENT, \
         author_id INTEGER NOT NULL REFERENCES authors(id), body TEXT NOT NULL, \
         subject_type TEXT NOT NULL, subject_id INTEGER NOT NULL)",
    ] {
        raw::execute(ddl).run().on(&db).await?;
    }
    let ann = Author::new()
        .set(Author::name, "ann")
        .create()
        .on(&db)
        .await?;
    let article = Article::new()
        .set(Article::title, "On trains")
        .create()
        .on(&db)
        .await?;
    let photo = Photo::new()
        .set(Photo::url, "/p/1.jpg")
        .create()
        .on(&db)
        .await?;
    // The setter takes a key of any declared target: `Id<Article>` or `Id<Photo>`.
    Note::new()
        .set(Note::author_id, ann.id)
        .set(Note::body, "n1")
        .set(Note::subject, article.id)
        .create()
        .on(&db)
        .await?;
    Note::new()
        .set(Note::author_id, ann.id)
        .set(Note::body, "n2")
        .set(Note::subject, photo.id)
        .create()
        .on(&db)
        .await?;
    Note::new()
        .set(Note::author_id, ann.id)
        .set(Note::body, "n3")
        .set(Note::subject, Subject::Article(article.id))
        .create()
        .on(&db)
        .await?;
    Ok((db, article, photo))
}

/// Exhaustive by construction: adding a target to `#[polymorphic]` breaks this match.
fn describe(record: &SubjectRecord) -> String {
    match record {
        SubjectRecord::Article(article) => format!("article:{}", article.title),
        SubjectRecord::Photo(photo) => format!("photo:{}", photo.url),
    }
}

#[tokio::test]
async fn the_field_is_a_closed_enum() -> Result<()> {
    let (db, article, photo) = setup().await?;

    let notes = Note::query().order(Note::id).all().on(&db).await?;
    assert_eq!(notes[0].subject, Subject::Article(article.id));
    assert_eq!(notes[1].subject, Subject::Photo(photo.id));
    let kinds: Vec<&str> = notes
        .iter()
        .map(|n| match &n.subject {
            Subject::Article(_) => "article",
            Subject::Photo(_) => "photo",
        })
        .collect();
    assert_eq!(kinds, ["article", "photo", "article"]);
    Ok(())
}

#[tokio::test]
async fn preload_yields_the_record_enum() -> Result<()> {
    let (db, _article, _photo) = setup().await?;

    let notes = Note::query()
        .includes(Note::subject)
        .order(Note::id)
        .all()
        .on(&db)
        .await?;
    let described: Vec<String> = notes.iter().map(|n| describe(n.subject())).collect();
    assert_eq!(
        described,
        ["article:On trains", "photo:/p/1.jpg", "article:On trains"]
    );

    // Together with an ordinary relation on the same query.
    let notes = Note::query()
        .includes(Note::author)
        .includes(Note::subject)
        .order(Note::id.desc())
        .limit(1)
        .all()
        .on(&db)
        .await?;
    assert_eq!(notes[0].author().name, "ann");
    assert_eq!(describe(notes[0].subject()), "article:On trains");
    Ok(())
}

#[tokio::test]
async fn preload_nested_under_a_relation() -> Result<()> {
    let (db, _article, _photo) = setup().await?;

    let authors = Author::query()
        .includes(Author::notes.includes(Note::subject).order(Note::id))
        .all()
        .on(&db)
        .await?;
    let described: Vec<String> = authors[0]
        .notes()
        .iter()
        .map(|n| describe(n.subject()))
        .collect();
    assert_eq!(
        described,
        ["article:On trains", "photo:/p/1.jpg", "article:On trains"]
    );
    Ok(())
}

#[tokio::test]
async fn conditions_on_the_reference() -> Result<()> {
    let (db, article, photo) = setup().await?;

    let about_article = Note::filter(Note::subject.eq(article.id))
        .count()
        .on(&db)
        .await?;
    assert_eq!(about_article, 2);
    let about_photo = Note::filter(Note::subject.eq(Subject::Photo(photo.id)))
        .count()
        .on(&db)
        .await?;
    assert_eq!(about_photo, 1);
    let photos = Note::filter(Note::subject.is_a::<Photo>())
        .all()
        .on(&db)
        .await?;
    assert_eq!(photos.len(), 1);
    assert_eq!(photos[0].body, "n2");

    // Re-pointing the reference writes both columns.
    let moved = photos[0]
        .clone()
        .change()
        .set(Note::subject, article.id)
        .update()
        .on(&db)
        .await?;
    assert_eq!(moved.subject, Subject::Article(article.id));
    assert_eq!(
        Note::filter(Note::subject.is_a::<Photo>())
            .count()
            .on(&db)
            .await?,
        0
    );
    Ok(())
}

#[tokio::test]
async fn an_unknown_stored_type_is_a_decode_error() -> Result<()> {
    let (db, _article, _photo) = setup().await?;
    raw::execute(
        "INSERT INTO notes (author_id, body, subject_type, subject_id) VALUES (1, 'x', 'Video', 1)",
    )
    .run()
    .on(&db)
    .await?;
    let outcome = Note::query().all().on(&db).await;
    assert!(
        matches!(outcome, Err(Error::Decode { .. })),
        "got {outcome:?}"
    );
    Ok(())
}

#[tokio::test]
async fn a_dangling_reference_is_reported() -> Result<()> {
    let (db, _article, _photo) = setup().await?;
    raw::execute("INSERT INTO notes (author_id, body, subject_type, subject_id) VALUES (1, 'x', 'Photo', 999)").run().on(&db)
    .await?;
    // The field still decodes; only the preload needs the record.
    assert_eq!(Note::count().on(&db).await?, 4);
    let outcome = Note::query().includes(Note::subject).all().on(&db).await;
    assert!(
        matches!(outcome, Err(Error::NotFound { model: "Photo", .. })),
        "got {outcome:?}"
    );
    Ok(())
}
