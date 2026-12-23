//! `Callbacks` (was `Hooks`), generated columns, `set_some`, the
//! email/url/uuid rules, `message = ".."` on every rule, `find_many` with raw keys, and the
//! serialized loaded wrapper. SQL snapshots and behaviour run on SQLite always and
//! Postgres when `ORM_PG_URL` is set. `docs/guide/basics.md` §"Generated columns" and
//! §"Rule messages" are `guide_generated_columns` and `guide_rule_messages`.

// Tests fail by panicking.
#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines,
    clippy::type_complexity
)]

use std::sync::{Arc, Mutex};

use loco_orm::error::ErrorKind;
use loco_orm::prelude::*;
use loco_orm::raw;

// -- models -------------------------------------------------------------------------

#[model(table_name = "b7m_notes", callbacks)]
pub struct Note {
    pub id: Id<Note>,
    pub title: String,
}

impl Callbacks for Note {
    fn before_create(new: &mut Draft<'_, Self>) -> Result<()> {
        if let Some(title) = new.get(Self::title) {
            new.set(Self::title, title.to_uppercase());
        }
        Ok(())
    }
}

/// A document with a public id the application never types.
#[model(table_name = "b7m_docs")]
pub struct Doc {
    pub id: Id<Doc>,
    #[column(generate = Uuid::new_v4)]
    pub pid: Uuid,
    pub title: String,
}

/// `slug` is filled by a callback.
#[model(table_name = "b7m_slugs", callbacks)]
pub struct Slugged {
    pub id: Id<Slugged>,
    pub title: String,
    #[column(generate)]
    pub slug: String,
}

impl Callbacks for Slugged {
    fn before_create(new: &mut Draft<'_, Self>) -> Result<()> {
        if let (Some(title), None) = (new.get(Self::title), new.get(Self::slug)) {
            new.set(Self::slug, title.to_lowercase().replace(' ', "-"));
        }
        Ok(())
    }
}

/// The same table, and nothing fills `slug`.
#[model(table_name = "b7m_slugs")]
pub struct Unslugged {
    pub id: Id<Unslugged>,
    pub title: String,
    #[column(generate)]
    pub slug: String,
}

#[model(table_name = "b7m_shelves")]
#[has_many(books: Book)]
pub struct Shelf {
    pub id: Id<Shelf>,
    pub name: String,
}

#[model(table_name = "b7m_books")]
#[belongs_to(shelf: Shelf)]
pub struct Book {
    pub id: Id<Book>,
    pub shelf_id: Id<Shelf>,
    #[column(generate = Uuid::new_v4)]
    pub pid: Uuid,
    pub title: String,
}

#[model(table_name = "b7m_profiles")]
pub struct Profile {
    pub id: Id<Profile>,
    pub name: String,
    pub bio: Option<String>,
    pub age: i32,
}

fn looks_like_code(value: &str) -> bool {
    value.starts_with("c-")
}

#[model(table_name = "b7m_tickets")]
pub struct Ticket {
    pub id: Id<Ticket>,
    #[validate(email(message = "needs to be a real address"))]
    pub contact: String,
    #[validate(length(minimum = 3, message = "is too short to be a title"))]
    pub title: String,
    #[validate(format(with = looks_like_code, message = "starts with c-"))]
    pub code: String,
}

#[model(table_name = "b7m_contacts")]
pub struct Contact {
    pub id: Id<Contact>,
    #[validate(email)]
    pub email: String,
    #[validate(url)]
    pub site: Option<String>,
    #[validate(uuid)]
    pub ref_id: String,
}

#[model(table_name = "b7m_rules")]
pub struct Rules {
    pub id: Id<Rules>,
    #[validate(length(minimum = 3, message = "way too short"))]
    pub title: String,
    #[validate(format = looks_like_code)]
    pub code: String,
    #[validate(format(with = looks_like_code, message = "bad shape"))]
    pub tag: String,
    #[validate(inclusion(list = [String::from("a"), String::from("b")], message = "pick one"))]
    pub kind: String,
    #[validate(range(min = 1, max = 5, message = "out of range"))]
    pub stars: i32,
}

#[derive(serde::Serialize)]
#[model(table_name = "b7m_authors")]
#[has_many(articles: Article)]
pub struct Author {
    pub id: Id<Author>,
    pub name: String,
}

#[derive(serde::Serialize)]
#[model(table_name = "b7m_articles")]
#[belongs_to(author: Author)]
pub struct Article {
    pub id: Id<Article>,
    pub author_id: Id<Author>,
    pub title: String,
}

// -- schema -------------------------------------------------------------------------

const SQLITE_DDL: [&str; 10] = [
    "CREATE TABLE b7m_notes (id INTEGER PRIMARY KEY AUTOINCREMENT, title TEXT NOT NULL)",
    "CREATE TABLE b7m_docs (id INTEGER PRIMARY KEY AUTOINCREMENT, pid BLOB NOT NULL, title TEXT NOT NULL UNIQUE)",
    "CREATE TABLE b7m_shelves (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
    "CREATE TABLE b7m_books (id INTEGER PRIMARY KEY AUTOINCREMENT, shelf_id INTEGER NOT NULL, pid BLOB NOT NULL, title TEXT NOT NULL)",
    "CREATE TABLE b7m_slugs (id INTEGER PRIMARY KEY AUTOINCREMENT, title TEXT NOT NULL, slug TEXT NOT NULL)",
    "CREATE TABLE b7m_profiles (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL, bio TEXT, age INTEGER NOT NULL)",
    "CREATE TABLE b7m_contacts (id INTEGER PRIMARY KEY AUTOINCREMENT, email TEXT NOT NULL, site TEXT, ref_id TEXT NOT NULL)",
    "CREATE TABLE b7m_rules (id INTEGER PRIMARY KEY AUTOINCREMENT, title TEXT NOT NULL, code TEXT NOT NULL, tag TEXT NOT NULL, kind TEXT NOT NULL, stars INTEGER NOT NULL)",
    "CREATE TABLE b7m_authors (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
    "CREATE TABLE b7m_articles (id INTEGER PRIMARY KEY AUTOINCREMENT, author_id INTEGER NOT NULL, title TEXT NOT NULL)",
];

const POSTGRES_DDL: [&str; 20] = [
    "DROP TABLE IF EXISTS b7m_books",
    "DROP TABLE IF EXISTS b7m_shelves",
    "DROP TABLE IF EXISTS b7m_notes",
    "DROP TABLE IF EXISTS b7m_docs",
    "DROP TABLE IF EXISTS b7m_slugs",
    "DROP TABLE IF EXISTS b7m_profiles",
    "DROP TABLE IF EXISTS b7m_contacts",
    "DROP TABLE IF EXISTS b7m_rules",
    "DROP TABLE IF EXISTS b7m_articles",
    "DROP TABLE IF EXISTS b7m_authors",
    "CREATE TABLE b7m_notes (id bigserial PRIMARY KEY, title text NOT NULL)",
    "CREATE TABLE b7m_docs (id bigserial PRIMARY KEY, pid uuid NOT NULL, title text NOT NULL UNIQUE)",
    "CREATE TABLE b7m_shelves (id bigserial PRIMARY KEY, name text NOT NULL)",
    "CREATE TABLE b7m_books (id bigserial PRIMARY KEY, shelf_id bigint NOT NULL, pid uuid NOT NULL, title text NOT NULL)",
    "CREATE TABLE b7m_slugs (id bigserial PRIMARY KEY, title text NOT NULL, slug text NOT NULL)",
    "CREATE TABLE b7m_profiles (id bigserial PRIMARY KEY, name text NOT NULL, bio text, age integer NOT NULL)",
    "CREATE TABLE b7m_contacts (id bigserial PRIMARY KEY, email text NOT NULL, site text, ref_id text NOT NULL)",
    "CREATE TABLE b7m_rules (id bigserial PRIMARY KEY, title text NOT NULL, code text NOT NULL, tag text NOT NULL, kind text NOT NULL, stars integer NOT NULL)",
    "CREATE TABLE b7m_authors (id bigserial PRIMARY KEY, name text NOT NULL)",
    "CREATE TABLE b7m_articles (id bigserial PRIMARY KEY, author_id bigint NOT NULL, title text NOT NULL)",
];

const DROP: [&str; 10] = [
    "DROP TABLE b7m_books",
    "DROP TABLE b7m_shelves",
    "DROP TABLE b7m_notes",
    "DROP TABLE b7m_docs",
    "DROP TABLE b7m_slugs",
    "DROP TABLE b7m_profiles",
    "DROP TABLE b7m_contacts",
    "DROP TABLE b7m_rules",
    "DROP TABLE b7m_articles",
    "DROP TABLE b7m_authors",
];

/// The statements `run` sends, from the statement hook.
async fn statements<T, F, Fut>(db: &Db, run: F) -> Result<(T, Vec<String>)>
where
    F: FnOnce() -> Fut,
    Fut: std::future::IntoFuture<Output = Result<T>>,
{
    let seen = Arc::new(Mutex::new(Vec::new()));
    let sink = seen.clone();
    db.on_statement(move |event| sink.lock().unwrap().push(event.sql().to_owned()));
    let out = run().await;
    db.on_statement(|_| {});
    let seen = seen.lock().unwrap().clone();
    out.map(|value| (value, seen))
}

fn kinds(error: &Error, column: impl loco_orm::error::ErrorKey) -> Vec<ErrorKind> {
    match error {
        Error::Validation(errors) => errors.kinds_on(column).cloned().collect(),
        other => panic!("expected a validation error, got {other}"),
    }
}

fn messages(error: &Error, column: impl loco_orm::error::ErrorKey) -> Vec<String> {
    match error {
        Error::Validation(errors) => errors.on(column).map(str::to_owned).collect(),
        other => panic!("expected a validation error, got {other}"),
    }
}

// -- checks -------------------------------------------------------------------------

/// `#[model(callbacks)]` and `impl Callbacks`: the rename only.
async fn callbacks_trait_runs(db: &Db) -> Result<()> {
    let note = Note::new()
        .set(Note::title, "hello")
        .create()
        .on(db)
        .await?;
    assert_eq!(note.title, "HELLO");
    Ok(())
}

/// basics.md "Patching a record".
pub struct ProfilePatch {
    pub name: Option<String>,
    pub bio: Option<String>,
    pub age: Option<i32>,
}

async fn guide_patch(db: &Db, profile: Profile, patch: ProfilePatch) -> Result<()> {
    let profile = profile
        .change()
        .set_some(Profile::name, patch.name)
        .set_some(Profile::bio, patch.bio)
        .set_some(Profile::age, patch.age)
        .update()
        .on(db)
        .await?;
    assert_eq!(
        (profile.name.as_str(), profile.bio.as_deref(), profile.age),
        ("P", Some("bio"), 40)
    );
    Ok(())
}

/// basics.md "Generated columns".
async fn guide_generated_columns(db: &Db) -> Result<()> {
    let document = Doc::new().set(Doc::title, "Plan").create().on(db).await?;
    assert_ne!(document.pid, Uuid::nil());
    Ok(())
}

/// basics.md "Built-in formats and rule messages".
fn guide_rule_messages() {
    let errors = Ticket::new()
        .set(Ticket::contact, "x")
        .set(Ticket::title, "ab")
        .set(Ticket::code, "x")
        .validate()
        .unwrap_err();
    assert_eq!(
        errors.on(Ticket::contact).collect::<Vec<_>>(),
        ["needs to be a real address"]
    );
    assert_eq!(
        errors.on(Ticket::title).collect::<Vec<_>>(),
        ["is too short to be a title"]
    );
    assert_eq!(
        errors.on(Ticket::code).collect::<Vec<_>>(),
        ["starts with c-"]
    );
    assert_eq!(
        errors.kinds_on(Ticket::title).cloned().collect::<Vec<_>>(),
        [ErrorKind::TooShort { count: 3 }]
    );
}

/// `generate = path`: unset gets a value, a given value wins, `insert_all` fills too.
async fn generate_path_fills_unset_column(db: &Db) -> Result<()> {
    let first = Doc::new().set(Doc::title, "a").create().on(db).await?;
    let second = Doc::new().set(Doc::title, "b").create().on(db).await?;
    assert_ne!(first.pid, second.pid);
    assert_ne!(first.pid, Uuid::nil());
    let given = Uuid::from_u128(7);
    let kept = Doc::new()
        .set(Doc::title, "c")
        .set(Doc::pid, given)
        .create()
        .on(db)
        .await?;
    assert_eq!(kept.pid, given);
    assert_eq!(Doc::find(kept.id).on(db).await?.pid, given);
    let many = db
        .transaction(async |tx| {
            Doc::insert_all([
                Doc::new().set(Doc::title, "d"),
                Doc::new()
                    .set(Doc::title, "e")
                    .set(Doc::pid, Uuid::from_u128(8)),
            ])
            .returning()
            .on(tx)
            .await
        })
        .await?;
    assert_ne!(many[0].pid, Uuid::nil());
    assert_eq!(many[1].pid, Uuid::from_u128(8));
    assert_ne!(many[0].pid, many[1].pid);
    Ok(())
}

/// Upsert and association builders fill a generated column too.
async fn generate_fills_upsert_and_builders(db: &Db) -> Result<()> {
    Doc::upsert(Doc::new().set(Doc::title, "up"))
        .on_conflict(Doc::title)
        .ignore()
        .run()
        .on(db)
        .await?;
    let stored = Doc::find_by(Doc::title.eq("up"))
        .on(db)
        .await?
        .expect("the upserted row");
    assert_ne!(stored.pid, Uuid::nil());
    let shelf = Shelf::new().set(Shelf::name, "S").create().on(db).await?;
    let built = shelf
        .assoc(Shelf::books)
        .build(Book::new().set(Book::title, "B"))
        .create()
        .on(db)
        .await?;
    assert_ne!(built.pid, Uuid::nil());
    assert_eq!(built.shelf_id, shelf.id);
    Ok(())
}

/// `generate` alone: a callback fills it; unset at the INSERT is `Blank` and no statement runs.
async fn generate_without_path_needs_a_callback(db: &Db) -> Result<()> {
    let filled = Slugged::new()
        .set(Slugged::title, "Hello World")
        .create()
        .on(db)
        .await?;
    assert_eq!(filled.slug, "hello-world");
    let given = Slugged::new()
        .set(Slugged::title, "Other")
        .set(Slugged::slug, "mine")
        .create()
        .on(db)
        .await?;
    assert_eq!(given.slug, "mine");

    let (outcome, seen) = statements(db, || async {
        Ok(Unslugged::new()
            .set(Unslugged::title, "nope")
            .create()
            .on(db)
            .await)
    })
    .await?;
    let error = outcome.unwrap_err();
    assert_eq!(kinds(&error, Unslugged::slug), vec![ErrorKind::Blank]);
    assert!(seen.is_empty(), "no statement runs: {seen:?}");
    // `skip_validation()` skips the rules, not this check: still `Blank`, still no statement.
    let (outcome, seen) = statements(db, || async {
        Ok(Unslugged::new()
            .set(Unslugged::title, "nope")
            .skip_validation()
            .create()
            .on(db)
            .await)
    })
    .await?;
    assert_eq!(
        kinds(&outcome.unwrap_err(), Unslugged::slug),
        vec![ErrorKind::Blank]
    );
    assert!(seen.is_empty(), "no statement runs: {seen:?}");
    let still = Unslugged::new()
        .set(Unslugged::title, "fine")
        .set(Unslugged::slug, "x")
        .create()
        .on(db)
        .await?;
    assert_eq!(still.slug, "x");
    Ok(())
}

/// `set_some(column, None)` leaves the column out of the statement.
async fn set_some_none_is_untouched(db: &Db, snapshot: &str) -> Result<()> {
    let profile = Profile::new()
        .set(Profile::name, "Ann")
        .set(Profile::age, 30)
        .create()
        .on(db)
        .await?;
    let (updated, seen) = statements(db, || {
        profile
            .clone()
            .change()
            .set_some(Profile::name, Some("Anna"))
            .set_some(Profile::bio, None::<String>)
            .set_some(Profile::age, None::<i32>)
            .update()
            .on(db)
    })
    .await?;
    assert_eq!(updated.name, "Anna");
    assert_eq!(updated.age, 30);
    assert_eq!(updated.bio, None);
    let update = seen
        .iter()
        .find(|s| s.starts_with("UPDATE"))
        .expect("an UPDATE");
    assert_eq!(update, snapshot, "{update}");
    // Every column `Some`.
    let all = Profile::find(profile.id)
        .on(db)
        .await?
        .change()
        .set_some(Profile::name, Some("Z"))
        .set_some(Profile::bio, Some("b"))
        .set_some(Profile::age, Some(31))
        .update()
        .on(db)
        .await?;
    assert_eq!(
        (all.name.as_str(), all.bio.as_deref(), all.age),
        ("Z", Some("b"), 31)
    );
    // Nothing `Some`: nothing to write.
    let current = Profile::find(profile.id).on(db).await?;
    let (same, seen) = statements(db, || {
        current
            .change()
            .set_some(Profile::name, None::<String>)
            .update()
            .on(db)
    })
    .await?;
    assert_eq!(same.name, "Z");
    assert!(
        seen.iter().all(|s| !s.starts_with("UPDATE")),
        "no UPDATE: {seen:?}"
    );
    Ok(())
}

/// `find_many([1, 2], db)`: raw keys.
async fn find_many_takes_raw_keys(db: &Db) -> Result<()> {
    let a = Profile::new()
        .set(Profile::name, "a")
        .set(Profile::age, 1)
        .create()
        .on(db)
        .await?;
    let b = Profile::new()
        .set(Profile::name, "b")
        .set(Profile::age, 2)
        .create()
        .on(db)
        .await?;
    let names: Vec<String> = Profile::find_many([b.id.into_inner(), a.id.into_inner()])
        .on(db)
        .await?
        .into_iter()
        .map(|p| p.name)
        .collect();
    assert_eq!(names, ["b", "a"]);
    let by_id: Vec<String> = Profile::find_many([a.id, b.id])
        .on(db)
        .await?
        .into_iter()
        .map(|p| p.name)
        .collect();
    assert_eq!(by_id, ["a", "b"]);
    assert!(Profile::find_many(Vec::<i64>::new())
        .on(db)
        .await?
        .is_empty());
    Ok(())
}

async fn validate_email_url_uuid(db: &Db) -> Result<()> {
    let ok = Contact::new()
        .set(Contact::email, "ann@example.com")
        .set(Contact::site, "https://example.com/a?b=1")
        .set(Contact::ref_id, "67e55044-10b1-426f-9247-bb680e5fe0c8")
        .create()
        .on(db)
        .await?;
    assert_eq!(ok.email, "ann@example.com");
    let no_site = Contact::new()
        .set(Contact::email, "a.b+c@sub.example.org")
        .set(Contact::ref_id, "67e55044-10b1-426f-9247-bb680e5fe0c8")
        .create()
        .on(db)
        .await?;
    assert_eq!(no_site.site, None);

    for bad in [
        "",
        "ann",
        "ann@",
        "@example.com",
        "ann@example",
        "a b@example.com",
        "a@@b.c",
        "ann@exa mple.com",
    ] {
        let error = Contact::new()
            .set(Contact::email, bad)
            .set(Contact::ref_id, "67e55044-10b1-426f-9247-bb680e5fe0c8")
            .create()
            .on(db)
            .await
            .unwrap_err();
        assert_eq!(
            kinds(&error, Contact::email),
            vec![ErrorKind::Invalid],
            "{bad:?}"
        );
    }
    for bad in [
        "example.com",
        "ftp://example.com",
        "http://",
        "https:///path",
        "http://a b.com",
    ] {
        let error = Contact::new()
            .set(Contact::email, "a@b.co")
            .set(Contact::site, bad)
            .set(Contact::ref_id, "67e55044-10b1-426f-9247-bb680e5fe0c8")
            .create()
            .on(db)
            .await
            .unwrap_err();
        assert_eq!(
            kinds(&error, Contact::site),
            vec![ErrorKind::Invalid],
            "{bad:?}"
        );
    }
    for bad in [
        "",
        "not-a-uuid",
        "67e5504410b1426f9247bb680e5fe0c8",
        "67e55044-10b1-426f-9247-bb680e5fe0cz",
    ] {
        let error = Contact::new()
            .set(Contact::email, "a@b.co")
            .set(Contact::ref_id, bad)
            .create()
            .on(db)
            .await
            .unwrap_err();
        assert_eq!(
            kinds(&error, Contact::ref_id),
            vec![ErrorKind::Invalid],
            "{bad:?}"
        );
    }
    Ok(())
}

/// `message = ".."` changes the text; the kind stays typed.
async fn message_on_length_and_format(db: &Db) -> Result<()> {
    let error = Rules::new()
        .set(Rules::title, "ab")
        .set(Rules::code, "x")
        .set(Rules::tag, "x")
        .set(Rules::kind, "z")
        .set(Rules::stars, 9)
        .create()
        .on(db)
        .await
        .unwrap_err();
    assert_eq!(
        kinds(&error, Rules::title),
        vec![ErrorKind::TooShort { count: 3 }]
    );
    assert_eq!(messages(&error, Rules::title), ["way too short"]);
    assert_eq!(kinds(&error, Rules::code), vec![ErrorKind::Invalid]);
    assert_eq!(messages(&error, Rules::code), ["is invalid"]);
    assert_eq!(kinds(&error, Rules::tag), vec![ErrorKind::Invalid]);
    assert_eq!(messages(&error, Rules::tag), ["bad shape"]);
    assert_eq!(kinds(&error, Rules::kind), vec![ErrorKind::Inclusion]);
    assert_eq!(messages(&error, Rules::kind), ["pick one"]);
    assert_eq!(
        kinds(&error, Rules::stars),
        vec![ErrorKind::LessThanOrEqualTo { count: "5".into() }]
    );
    assert_eq!(messages(&error, Rules::stars), ["out of range"]);
    let ok = Rules::new()
        .set(Rules::title, "abc")
        .set(Rules::code, "c-1")
        .set(Rules::tag, "c-2")
        .set(Rules::kind, "a")
        .set(Rules::stars, 3)
        .create()
        .on(db)
        .await?;
    assert_eq!(ok.stars, 3);
    Ok(())
}

/// The loaded wrapper serializes as the model's fields, then each relation by name.
async fn loaded_wrapper_serializes(db: &Db) -> Result<()> {
    let ann = Author::new()
        .set(Author::name, "Ann")
        .create()
        .on(db)
        .await?;
    let one = Article::new()
        .set(Article::author_id, ann.id)
        .set(Article::title, "One")
        .create()
        .on(db)
        .await?;
    let two = Article::new()
        .set(Article::author_id, ann.id)
        .set(Article::title, "Two")
        .create()
        .on(db)
        .await?;
    let articles = [one, two];
    let loaded = Author::query()
        .includes(Author::articles)
        .sole()
        .on(db)
        .await?;
    let json = serde_json::to_value(&loaded).unwrap();
    let ids: Vec<i64> = articles.iter().map(|a| a.id.into_inner()).collect();
    let expected = serde_json::json!({
        "id": ann.id.into_inner(),
        "name": "Ann",
        "articles": [
            { "id": ids[0], "author_id": ann.id.into_inner(), "title": "One" },
            { "id": ids[1], "author_id": ann.id.into_inner(), "title": "Two" },
        ],
    });
    assert_eq!(json, expected);
    let article = Article::query()
        .includes(Article::author)
        .first()
        .on(db)
        .await?
        .unwrap();
    let json = serde_json::to_value(&article).unwrap();
    assert_eq!(
        json,
        serde_json::json!({
            "id": ids[0],
            "author_id": ann.id.into_inner(),
            "title": "One",
            "author": { "id": ann.id.into_inner(), "name": "Ann" },
        })
    );
    Ok(())
}

async fn every_check(db: &Db, ddl: &[&str], update_snapshot: &str) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    callbacks_trait_runs(db).await?;
    generate_path_fills_unset_column(db).await?;
    generate_fills_upsert_and_builders(db).await?;
    generate_without_path_needs_a_callback(db).await?;
    set_some_none_is_untouched(db, update_snapshot).await?;
    find_many_takes_raw_keys(db).await?;
    guide_generated_columns(db).await?;
    guide_rule_messages();
    let patched = Profile::new()
        .set(Profile::name, "Q")
        .set(Profile::age, 1)
        .create()
        .on(db)
        .await?;
    guide_patch(
        db,
        patched,
        ProfilePatch {
            name: Some("P".into()),
            bio: Some("bio".into()),
            age: Some(40),
        },
    )
    .await?;
    validate_email_url_uuid(db).await?;
    message_on_length_and_format(db).await?;
    loaded_wrapper_serializes(db).await
}

#[test]
fn validators_by_themselves() {
    use loco_orm::validate::{email, format_str, url, uuid};
    assert_eq!(email(None), None);
    assert_eq!(email(Some("a@b.co")), None);
    assert_eq!(email(Some("a@b")), Some(ErrorKind::Invalid));
    assert_eq!(url(None), None);
    assert_eq!(url(Some("http://localhost:3000/x")), None);
    assert_eq!(url(Some("mailto:a@b.co")), Some(ErrorKind::Invalid));
    assert_eq!(uuid(None), None);
    assert_eq!(uuid(Some("67e55044-10b1-426f-9247-bb680e5fe0c8")), None);
    assert_eq!(
        uuid(Some("{67e55044-10b1-426f-9247-bb680e5fe0c8}")),
        Some(ErrorKind::Invalid)
    );
    assert_eq!(format_str(Some("c-1"), looks_like_code, true), None);
    assert_eq!(
        format_str(Some("x"), looks_like_code, true),
        Some(ErrorKind::Invalid)
    );
    assert_eq!(
        format_str(None, looks_like_code, true),
        Some(ErrorKind::Invalid)
    );
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    every_check(
        &db,
        &SQLITE_DDL,
        r#"UPDATE "b7m_profiles" SET "name" = ? WHERE "b7m_profiles"."id" = ?"#,
    )
    .await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("b7m_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    every_check(
        &db,
        &POSTGRES_DDL,
        r#"UPDATE "b7m_profiles" SET "name" = $1 WHERE "b7m_profiles"."id" = $2"#,
    )
    .await?;
    for statement in DROP {
        raw::execute(statement).run().on(&db).await?;
    }
    Ok(())
}
