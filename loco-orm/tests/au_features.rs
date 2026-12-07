//! Unit AU (D209): `Graph::through`, the position of a has_one/has_many autosave in a model's
//! callback chain, and association callbacks. SQL snapshots for SQLite and Postgres; the
//! behaviour runs against SQLite always and Postgres when `ORM_PG_URL` is set.
//! `docs/guide/querying.md` §110 is `guide_example`.

// Tests fail by panicking.
#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines,
    clippy::type_complexity
)]

use std::sync::{Arc, Mutex};

use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::{Destroy, Graph};

#[model(table = "au_posts")]
#[has_many(readers: Reader, foreign_key = post_id)]
#[has_many(people: Person, through = readers, source = person)]
pub struct Post {
    pub id: Id<Post>,
    pub title: Option<String>,
}

#[model(table = "au_people")]
pub struct Person {
    pub id: Id<Person>,
    #[validate(presence)]
    pub name: Option<String>,
}

#[model(table = "au_readers")]
#[belongs_to(post: Post, foreign_key = post_id)]
#[belongs_to(person: Person, foreign_key = person_id)]
pub struct Reader {
    pub id: Id<Reader>,
    pub post_id: Option<Id<Post>>,
    pub person_id: Option<Id<Person>>,
    pub skimmer: Option<bool>,
}

/// A reader that is never valid: the join record's own rule.
#[model(table = "au_readers")]
#[belongs_to(person: Person, foreign_key = person_id)]
pub struct BadReader {
    pub id: Id<BadReader>,
    pub post_id: Option<i64>,
    pub person_id: Option<Id<Person>>,
    #[validate(presence)]
    pub skimmer: Option<bool>,
}

#[model(table = "au_posts")]
#[has_many(readers: BadReader, foreign_key = post_id)]
#[has_many(people: Person, through = readers, source = person)]
pub struct StrictPost {
    pub id: Id<StrictPost>,
    pub title: Option<String>,
}

const SQLITE_DDL: [&str; 3] = [
    "CREATE TABLE au_posts (id INTEGER PRIMARY KEY AUTOINCREMENT, title TEXT)",
    "CREATE TABLE au_people (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT)",
    "CREATE TABLE au_readers (id INTEGER PRIMARY KEY AUTOINCREMENT, post_id INTEGER, person_id INTEGER, skimmer INTEGER)",
];

const POSTGRES_DDL: [&str; 6] = [
    "DROP TABLE IF EXISTS au_readers",
    "DROP TABLE IF EXISTS au_people",
    "DROP TABLE IF EXISTS au_posts",
    "CREATE TABLE au_posts (id bigserial PRIMARY KEY, title text)",
    "CREATE TABLE au_people (id bigserial PRIMARY KEY, name text)",
    "CREATE TABLE au_readers (id bigserial PRIMARY KEY, post_id bigint, person_id bigint, skimmer boolean)",
];

/// Every statement the pool sends once [`Seen::on`] was called, in order.
#[derive(Clone, Default)]
struct Seen(Arc<Mutex<Vec<String>>>);

impl Seen {
    fn on(db: &Db) -> Self {
        let seen = Self::default();
        let sink = seen.0.clone();
        db.on_statement(move |event| sink.lock().unwrap().push(event.sql().to_owned()));
        seen
    }

    fn take(&self) -> Vec<String> {
        std::mem::take(&mut *self.0.lock().unwrap())
    }
}

/// The statements, placeholders folded to `?`, `RETURNING` and transaction control dropped.
fn plain(statements: Vec<String>) -> Vec<String> {
    statements
        .into_iter()
        .map(|s| {
            let mut out = String::new();
            let mut chars = s.chars().peekable();
            while let Some(c) = chars.next() {
                if c == '$' && chars.peek().is_some_and(char::is_ascii_digit) {
                    while chars.peek().is_some_and(char::is_ascii_digit) {
                        chars.next();
                    }
                    out.push('?');
                } else {
                    out.push(c);
                }
            }
            out.split(" RETURNING ").next().unwrap().to_owned()
        })
        .filter(|s| {
            !s.starts_with("BEGIN") && !s.starts_with("COMMIT") && !s.starts_with("ROLLBACK")
        })
        .filter(|s| !s.starts_with("SAVEPOINT") && !s.starts_with("RELEASE"))
        .collect()
}

/// `post.people = [person]; post.save`: the post, the person, then the join row with both keys.
async fn guide_example(db: &Db) -> Result<Post> {
    Graph::create(Post::new().title("Hello"))
        .through(Post::people, Person::new().name("Sean"))
        .save(db)
        .await
}

async fn names(post: &Post, db: &Db) -> Result<Vec<Option<String>>> {
    Ok(post
        .related(Post::people)
        .order_by(Person::id)
        .all(db)
        .await?
        .into_iter()
        .map(|p| p.name)
        .collect())
}

async fn every_check(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run(db).await?;
    }
    let seen = Seen::on(db);

    // A new owner with a new target: the post, the person, one join row with both ids.
    seen.take();
    let post = guide_example(db).await?;
    assert_eq!(
        plain(seen.take()),
        [
            "INSERT INTO \"au_posts\" (\"title\") VALUES (?)",
            "INSERT INTO \"au_people\" (\"name\") VALUES (?)",
            "INSERT INTO \"au_readers\" (\"post_id\", \"person_id\") VALUES (?, ?)",
        ]
    );
    assert_eq!(names(&post, db).await?, [Some("Sean".to_owned())]);
    let reader = Reader::query().first(db).await?.expect("a join row");
    assert_eq!(reader.post_id, Some(post.id));
    let sean = Person::query().first(db).await?.expect("a person");
    assert_eq!(reader.person_id, Some(sean.id));

    // A stored target is linked once, however often the graph is saved.
    for _ in 0..2 {
        Graph::of(&post)
            .through(Post::people, Graph::of(&sean))
            .save(db)
            .await?;
    }
    assert_eq!(Reader::query().count(db).await?, 1);

    // A stored owner takes a second new target; the join row carries its own columns.
    Graph::of(&post)
        .through_with(
            Post::people,
            Person::new().name("Bob"),
            Reader::new().skimmer(true),
        )
        .save(db)
        .await?;
    assert_eq!(
        names(&post, db).await?,
        [Some("Sean".to_owned()), Some("Bob".to_owned())]
    );
    assert_eq!(
        Reader::query().filter(Reader::skimmer.eq(true)).count(db).await?,
        1
    );

    // `Destroy` unlinks and keeps the person.
    Graph::of(&post)
        .through(Post::people, Destroy(sean.clone()))
        .save(db)
        .await?;
    assert_eq!(names(&post, db).await?, [Some("Bob".to_owned())]);
    assert_eq!(Person::query().count(db).await?, 2);

    // An invalid target fails the graph and nothing is written.
    let posts = Post::query().count(db).await?;
    let bad = Graph::create(Post::new().title("Ghost")).through(Post::people, Person::new());
    assert!(bad.validate().is_err());
    assert!(bad.save(db).await.is_err());
    assert_eq!(Post::query().count(db).await?, posts);

    // The join record's own rules count: nothing is written, the relation is `is invalid`.
    let strict = Graph::create(StrictPost::new().title("Strict"))
        .through(StrictPost::people, Person::new().name("Lary"));
    let errors = strict.validate().unwrap_err();
    assert_eq!(errors.full_messages(), ["Readers is invalid"]);
    assert!(matches!(strict.save(db).await, Err(Error::Validation(_))));
    assert_eq!(Post::query().count(db).await?, posts);
    assert_eq!(Person::query().count(db).await?, 2);
    Ok(())
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    every_check(&db, &SQLITE_DDL).await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = std::env::var("ORM_PG_URL") else {
        eprintln!("au_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    every_check(&db, &POSTGRES_DDL).await?;
    for statement in [
        "DROP TABLE au_readers",
        "DROP TABLE au_people",
        "DROP TABLE au_posts",
    ] {
        raw::execute(statement).run(&db).await?;
    }
    Ok(())
}
