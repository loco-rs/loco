//! `#[validate(..)]` on model fields (SPEC §6.9). A rule is checked before the
//! statement is sent, so a failed write sends no SQL and so has no snapshot; the tests run
//! against SQLite always and Postgres when `ORM_PG_URL` is set.
//! `docs/guide/basics.md` "Validations" is `guide_validations`.

// Tests fail by panicking.
#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines,
    clippy::type_complexity
)]

use loco_orm::error::ErrorKind;
use loco_orm::prelude::*;
use loco_orm::raw;

fn is_slug(value: &str) -> bool {
    !value.is_empty() && value.chars().all(|c| c.is_ascii_lowercase() || c == '-')
}

fn not_reserved(value: &String) -> std::result::Result<(), String> {
    if value == "admin" {
        Err("is reserved".to_owned())
    } else {
        Ok(())
    }
}

#[model(table_name = "w2e_posts")]
pub struct Post {
    pub id: Id<Post>,
    #[validate(presence, length(minimum = 3, maximum = 10))]
    pub title: String,
    #[validate(format = is_slug, custom = not_reserved, allow_nil)]
    pub slug: Option<String>,
    #[validate(range(min = 1, max = 5), allow_nil)]
    pub rating: Option<i32>,
    #[validate(inclusion = ["draft".to_string(), "live".to_string()], allow_nil)]
    pub state: Option<String>,
    #[validate(absence)]
    pub internal: Option<String>,
}

const SQLITE_DDL: [&str; 1] = [
    "CREATE TABLE w2e_posts (id INTEGER PRIMARY KEY AUTOINCREMENT, title TEXT NOT NULL, \
     slug TEXT, rating INTEGER, state TEXT, internal TEXT)",
];

const POSTGRES_DDL: [&str; 2] = [
    "DROP TABLE IF EXISTS w2e_posts",
    "CREATE TABLE w2e_posts (id bigserial PRIMARY KEY, title text NOT NULL, \
     slug text, rating integer, state text, internal text)",
];

fn kinds(error: &Error, column: impl loco_orm::error::ErrorKey) -> Vec<ErrorKind> {
    match error {
        Error::Validation(errors) => errors.kinds_on(column).cloned().collect(),
        other => panic!("expected a validation error, got {other}"),
    }
}

/// Validations in the guide: a rule per column, run before the statement.
async fn guide_validations(db: &Db) -> Result<()> {
    let failed = Post::new()
        .set(Post::title, "ab")
        .create()
        .on(db)
        .await
        .unwrap_err();
    assert_eq!(
        kinds(&failed, Post::title),
        vec![ErrorKind::TooShort { count: 3 }]
    );
    let Error::Validation(errors) = &failed else {
        panic!("not a validation error");
    };
    assert_eq!(
        errors.full_messages(),
        vec!["Title is too short (minimum is 3 characters)"]
    );
    // `valid?` without writing.
    assert!(Post::new().set(Post::title, "hello").validate().is_ok());
    // `save(validate: false)`.
    Post::new()
        .set(Post::title, "ab")
        .skip_validation()
        .create()
        .on(db)
        .await?;
    Ok(())
}

async fn every_check(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    guide_validations(db).await?;
    let before = Post::query().count().on(db).await?;

    // Every rule, each answering its own kind.
    let bad = Post::new()
        .set(Post::title, "   ")
        .set(Post::slug, "Not A Slug")
        .set(Post::rating, 9)
        .set(Post::state, "gone")
        .set(Post::internal, "x")
        .create()
        .on(db)
        .await
        .unwrap_err();
    assert!(kinds(&bad, Post::title).contains(&ErrorKind::Blank));
    assert_eq!(kinds(&bad, Post::slug), vec![ErrorKind::Invalid]);
    assert_eq!(
        kinds(&bad, Post::rating),
        vec![ErrorKind::LessThanOrEqualTo { count: "5".into() }]
    );
    assert_eq!(kinds(&bad, Post::state), vec![ErrorKind::Inclusion]);
    assert_eq!(kinds(&bad, Post::internal), vec![ErrorKind::Present]);
    let custom = Post::new()
        .set(Post::title, "fine")
        .set(Post::slug, "admin")
        .create()
        .on(db)
        .await
        .unwrap_err();
    assert_eq!(kinds(&custom, Post::slug), vec![ErrorKind::Custom]);

    // A failed create sent nothing.
    assert_eq!(Post::query().count().on(db).await?, before);

    // NULL passes every rule but presence and absence.
    let ok = Post::new()
        .set(Post::title, "hello")
        .create()
        .on(db)
        .await?;

    // An update checks the columns it sets, not the ones it leaves.
    let kept = ok
        .change()
        .set(Post::slug, "fine-slug")
        .update()
        .on(db)
        .await?;
    assert_eq!(kept.slug.as_deref(), Some("fine-slug"));
    let broken = kept
        .clone()
        .change()
        .set(Post::rating, 0)
        .update()
        .on(db)
        .await
        .unwrap_err();
    assert_eq!(
        kinds(&broken, Post::rating),
        vec![ErrorKind::GreaterThanOrEqualTo { count: "1".into() }]
    );
    let stored = Post::find(kept.id).on(db).await?;
    assert_eq!(stored.rating, None);
    assert!(stored
        .clone()
        .change()
        .set(Post::rating, 0)
        .validate()
        .is_err());
    stored
        .change()
        .set(Post::rating, 0)
        .skip_validation()
        .update()
        .on(db)
        .await?;

    // Bulk inserts check every row before the first statement.
    let rows = [
        Post::new().set(Post::title, "good"),
        Post::new().set(Post::title, "x"),
    ];
    let result = db
        .transaction(async |tx| Post::insert_all(rows).run().on(tx).await)
        .await;
    assert!(matches!(result, Err(Error::Validation(_))));
    Ok(())
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    every_check(&db, &SQLITE_DDL).await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("w2e_validations: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    every_check(&db, &POSTGRES_DDL).await
}
