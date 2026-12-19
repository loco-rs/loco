//! Association proxies after B7-P (D156): `db` is the last argument of every writer,
//! `first_or_create` / `find_or_create_by` answer `(row, created)`, `replace` and `set_ids`
//! answer how many links they added, the proxy keeps only `load`, `contains`, `ids` and
//! `collection` (everything else is `owner.related(rel)`), and `Loaded` is `Collection`.
//! Behaviour on SQLite always and Postgres when `ORM_PG_URL` is set.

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
use loco_orm::Collection;

#[model(table_name = "b7p_authors")]
#[has_many(books: Book, foreign_key = author_id, dependent = nullify)]
#[has_one(profile: Profile, dependent = nullify)]
pub struct Author {
    pub id: Id<Author>,
    pub name: String,
}

#[model(table_name = "b7p_books")]
#[belongs_to(author: Author)]
pub struct Book {
    pub id: Id<Book>,
    pub author_id: Option<Id<Author>>,
    pub title: String,
}

#[model(table_name = "b7p_profiles")]
#[belongs_to(author: Author)]
pub struct Profile {
    pub id: Id<Profile>,
    pub author_id: Option<Id<Author>>,
    pub bio: String,
}

#[model(table_name = "b7p_clubs")]
#[has_many(memberships: Membership, foreign_key = club_id)]
#[has_many(members: Member, through = memberships, source = member)]
pub struct Club {
    pub id: Id<Club>,
    pub name: String,
}

#[model(table_name = "b7p_members")]
#[has_one(membership: Membership, foreign_key = member_id)]
#[has_one(club: Club, through = membership, source = club)]
pub struct Member {
    pub id: Id<Member>,
    pub name: String,
}

#[model(table_name = "b7p_memberships")]
#[belongs_to(club: Club)]
#[belongs_to(member: Member)]
pub struct Membership {
    pub id: Id<Membership>,
    pub club_id: Id<Club>,
    pub member_id: Id<Member>,
    #[column(default)]
    pub note: Option<String>,
}

#[model(table_name = "b7p_devs")]
#[has_and_belongs_to_many(projects: Project, join_table = "b7p_devs_projects")]
pub struct Dev {
    pub id: Id<Dev>,
    pub name: String,
}

#[model(table_name = "b7p_projects")]
pub struct Project {
    pub id: Id<Project>,
    pub name: String,
}

const TABLES: [&str; 8] = [
    "b7p_devs_projects",
    "b7p_projects",
    "b7p_devs",
    "b7p_memberships",
    "b7p_members",
    "b7p_clubs",
    "b7p_profiles",
    "b7p_books",
];

const SQLITE_DDL: [&str; 9] = [
    "CREATE TABLE b7p_authors (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
    "CREATE TABLE b7p_books (id INTEGER PRIMARY KEY AUTOINCREMENT, author_id INTEGER, title TEXT NOT NULL)",
    "CREATE TABLE b7p_profiles (id INTEGER PRIMARY KEY AUTOINCREMENT, author_id INTEGER, bio TEXT NOT NULL)",
    "CREATE TABLE b7p_clubs (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
    "CREATE TABLE b7p_members (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
    "CREATE TABLE b7p_memberships (id INTEGER PRIMARY KEY AUTOINCREMENT, club_id INTEGER NOT NULL, member_id INTEGER NOT NULL, note TEXT)",
    "CREATE TABLE b7p_devs (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
    "CREATE TABLE b7p_projects (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
    "CREATE TABLE b7p_devs_projects (dev_id INTEGER NOT NULL, project_id INTEGER NOT NULL)",
];

const POSTGRES_DDL: [&str; 9] = [
    "CREATE TABLE b7p_authors (id bigserial PRIMARY KEY, name text NOT NULL)",
    "CREATE TABLE b7p_books (id bigserial PRIMARY KEY, author_id bigint, title text NOT NULL)",
    "CREATE TABLE b7p_profiles (id bigserial PRIMARY KEY, author_id bigint, bio text NOT NULL)",
    "CREATE TABLE b7p_clubs (id bigserial PRIMARY KEY, name text NOT NULL)",
    "CREATE TABLE b7p_members (id bigserial PRIMARY KEY, name text NOT NULL)",
    "CREATE TABLE b7p_memberships (id bigserial PRIMARY KEY, club_id bigint NOT NULL, member_id bigint NOT NULL, note text)",
    "CREATE TABLE b7p_devs (id bigserial PRIMARY KEY, name text NOT NULL)",
    "CREATE TABLE b7p_projects (id bigserial PRIMARY KEY, name text NOT NULL)",
    "CREATE TABLE b7p_devs_projects (dev_id bigint NOT NULL, project_id bigint NOT NULL)",
];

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
                out
            })
            .filter(|s| {
                !s.starts_with("BEGIN") && !s.starts_with("COMMIT") && !s.starts_with("ROLLBACK")
            })
            .collect()
    }
}

async fn drop_all(db: &Db) -> Result<()> {
    raw::execute("DROP TABLE IF EXISTS b7p_authors")
        .run()
        .on(db)
        .await?;
    for table in TABLES {
        raw::execute(&format!("DROP TABLE IF EXISTS {table}"))
            .run()
            .on(db)
            .await?;
    }
    Ok(())
}

/// Every writer with `db` last, and `Collection` for the loaded type.
async fn proxy_writers_take_db_last(db: &Db) -> Result<()> {
    let ann = Author::new()
        .set(Author::name, "Ann")
        .create()
        .on(db)
        .await?;
    let book = Book::new().set(Book::title, "b").create().on(db).await?;
    let other = Book::new().set(Book::title, "o").create().on(db).await?;

    // has_many
    let books = ann.assoc(Author::books);
    let built = books.build(Book::new().set(Book::title, "built"));
    built.create().on(db).await?;
    let made = books
        .create(Book::new().set(Book::title, "made"))
        .on(db)
        .await?;
    books.push(&book).on(db).await?;
    books.push(&other).on(db).await?;
    assert_eq!(books.delete(&other).on(db).await?, 1);
    assert_eq!(
        books
            .replace(std::slice::from_ref(&made))
            .on(db)
            .await?
            .iter()
            .map(|b| b.id)
            .collect::<Vec<_>>(),
        [made.id]
    );
    assert_eq!(books.set_ids([made.id]).on(db).await?, 0);
    assert_eq!(books.delete_all(Dependent::Nullify).on(db).await?, 1);
    assert_eq!(books.clear().on(db).await?, 0);

    // has_one
    let profile = ann.assoc(Author::profile);
    let first = profile
        .create(Profile::new().set(Profile::bio, "one"))
        .on(db)
        .await?;
    let second = Profile::new()
        .set(Profile::bio, "two")
        .create()
        .on(db)
        .await?;
    profile.set(&second).on(db).await?;
    assert!(profile
        .reload()
        .on(db)
        .await?
        .is_some_and(|p| p.id == second.id));
    assert!(profile.clear().on(db).await?);
    assert_eq!(first.bio, "one");

    // belongs_to (optional)
    let owned = book.assoc(Book::author);
    owned.set(&ann).on(db).await?;
    let (_, _) = owned
        .create(Author::new().set(Author::name, "Made"))
        .on(db)
        .await?;
    owned.clear().on(db).await?;

    // has_many through
    let club = Club::new().set(Club::name, "c").create().on(db).await?;
    let (m1, m2) = (
        Member::new()
            .set(Member::name, "m1")
            .create()
            .on(db)
            .await?,
        Member::new()
            .set(Member::name, "m2")
            .create()
            .on(db)
            .await?,
    );
    let members = club.assoc(Club::members);
    members.push(&m1).on(db).await?;
    members
        .push_with(&m2, Membership::new().set(Membership::note, "n"))
        .on(db)
        .await?;
    assert!(members.contains(&m2, db).await?);
    let m3 = members
        .create(Member::new().set(Member::name, "m3"))
        .on(db)
        .await?;
    let m4 = members
        .create_with(
            Member::new().set(Member::name, "m4"),
            Membership::new().set(Membership::note, "x"),
        )
        .on(db)
        .await?;
    assert_eq!(members.delete(&m3).on(db).await?, 1);
    assert_eq!(members.destroy(&m4).on(db).await?, 1);
    assert_eq!(members.replace(&[m1.clone(), m3.clone()]).on(db).await?, 1);
    assert_eq!(members.set_ids([m1.id, m2.id]).on(db).await?, 1);
    assert_eq!(members.delete_all(Dependent::DeleteAll).on(db).await?, 2);
    assert_eq!(members.clear().on(db).await?, 0);

    // has_one through
    let club_of = m1.assoc(Member::club);
    club_of.set(&club).on(db).await?;
    let made_club = club_of
        .create(Club::new().set(Club::name, "made"))
        .on(db)
        .await?;
    assert_eq!(made_club.name, "made");
    assert!(club_of.clear().on(db).await?);

    // has_and_belongs_to_many
    let dev = Dev::new().set(Dev::name, "d").create().on(db).await?;
    let (p1, p2) = (
        Project::new()
            .set(Project::name, "p1")
            .create()
            .on(db)
            .await?,
        Project::new()
            .set(Project::name, "p2")
            .create()
            .on(db)
            .await?,
    );
    let projects = dev.assoc(Dev::projects);
    projects.push(&p1).on(db).await?;
    projects.push_all(&[p1.clone(), p2.clone()]).on(db).await?;
    let p3 = projects
        .create(Project::new().set(Project::name, "p3"))
        .on(db)
        .await?;
    assert_eq!(projects.delete(&p3).on(db).await?, 1);
    assert_eq!(
        projects
            .delete_all_of(std::slice::from_ref(&p1))
            .on(db)
            .await?,
        2
    );
    assert_eq!(projects.replace(std::slice::from_ref(&p1)).on(db).await?, 1);
    assert_eq!(projects.set_ids([p1.id, p2.id]).on(db).await?, 1);
    assert_eq!(projects.clear().on(db).await?, 2);
    Ok(())
}

async fn first_or_create_reports_created(db: &Db) -> Result<()> {
    // has_many
    let ann = Author::new()
        .set(Author::name, "foc")
        .create()
        .on(db)
        .await?;
    let books = ann.assoc(Author::books);
    let (a, created) = books
        .first_or_create(Book::new().set(Book::title, "one"), db)
        .await?;
    assert!(created);
    let (b, created) = books
        .first_or_create(Book::new().set(Book::title, "two"), db)
        .await?;
    assert!(!created);
    assert_eq!(a.id, b.id);

    // through
    let club = Club::new().set(Club::name, "foc").create().on(db).await?;
    let members = club.assoc(Club::members);
    let (a, created) = members
        .first_or_create(Member::new().set(Member::name, "m"), db)
        .await?;
    assert!(created);
    let (b, created) = members
        .first_or_create(Member::new().set(Member::name, "n"), db)
        .await?;
    assert!(!created);
    assert_eq!(a.id, b.id);

    // habtm
    let dev = Dev::new().set(Dev::name, "foc").create().on(db).await?;
    let projects = dev.assoc(Dev::projects);
    let (a, created) = projects
        .first_or_create(Project::new().set(Project::name, "p"), db)
        .await?;
    assert!(created);
    let (b, created) = projects
        .first_or_create(Project::new().set(Project::name, "q"), db)
        .await?;
    assert!(!created);
    assert_eq!(a.id, b.id);
    Ok(())
}

async fn find_or_create_by_on_through_and_habtm(db: &Db) -> Result<()> {
    let club = Club::new().set(Club::name, "fcb").create().on(db).await?;
    let members = club.assoc(Club::members);
    let (a, created) = members
        .find_or_create_by(
            Member::name.eq("x"),
            Member::new().set(Member::name, "x"),
            db,
        )
        .await?;
    assert!(created);
    let (b, created) = members
        .find_or_create_by(
            Member::name.eq("x"),
            Member::new().set(Member::name, "x"),
            db,
        )
        .await?;
    assert!(!created);
    assert_eq!(a.id, b.id);
    // The row the condition matches must be the owner's: another club's "x" does not count.
    let other = Club::new().set(Club::name, "other").create().on(db).await?;
    let (c, created) = other
        .assoc(Club::members)
        .find_or_create_by(
            Member::name.eq("x"),
            Member::new().set(Member::name, "x"),
            db,
        )
        .await?;
    assert!(created);
    assert_ne!(c.id, a.id);

    let dev = Dev::new().set(Dev::name, "fcb").create().on(db).await?;
    let projects = dev.assoc(Dev::projects);
    let (a, created) = projects
        .find_or_create_by(
            Project::name.eq("y"),
            Project::new().set(Project::name, "y"),
            db,
        )
        .await?;
    assert!(created);
    let (b, created) = projects
        .find_or_create_by(
            Project::name.eq("y"),
            Project::new().set(Project::name, "y"),
            db,
        )
        .await?;
    assert!(!created);
    assert_eq!(a.id, b.id);
    assert_eq!(dev.related(Dev::projects).count().on(db).await?, 1);
    Ok(())
}

async fn replace_answers_links_added(db: &Db) -> Result<()> {
    // The same inputs on a has_many, a through and a habtm: three targets, then a list that
    // keeps one, drops one and adds one.
    let ann = Author::new()
        .set(Author::name, "rep")
        .create()
        .on(db)
        .await?;
    let books = [
        Book::new().set(Book::title, "1").create().on(db).await?,
        Book::new().set(Book::title, "2").create().on(db).await?,
        Book::new().set(Book::title, "3").create().on(db).await?,
    ];
    let has_many = ann.assoc(Author::books);
    let ids = |rows: Vec<Book>| rows.iter().map(|b| b.id).collect::<Vec<_>>();
    // `replace` answers the collection as it now is, in the order given
    assert_eq!(
        ids(has_many.replace(&books[..2]).on(db).await?),
        [books[0].id, books[1].id]
    );
    assert_eq!(
        ids(has_many.replace(&books[1..]).on(db).await?),
        ids(books[1..].to_vec())
    );
    assert_eq!(
        ids(has_many.replace(&books[1..]).on(db).await?),
        ids(books[1..].to_vec())
    );
    assert_eq!(has_many.set_ids([books[0].id]).on(db).await?, 1);

    let club = Club::new().set(Club::name, "rep").create().on(db).await?;
    let members = [
        Member::new().set(Member::name, "1").create().on(db).await?,
        Member::new().set(Member::name, "2").create().on(db).await?,
        Member::new().set(Member::name, "3").create().on(db).await?,
    ];
    let through = club.assoc(Club::members);
    assert_eq!(through.replace(&members[..2]).on(db).await?, 2);
    assert_eq!(through.replace(&members[1..]).on(db).await?, 1);
    assert_eq!(through.replace(&members[1..]).on(db).await?, 0);
    assert_eq!(through.set_ids([members[0].id]).on(db).await?, 1);

    let dev = Dev::new().set(Dev::name, "rep").create().on(db).await?;
    let projects = [
        Project::new()
            .set(Project::name, "1")
            .create()
            .on(db)
            .await?,
        Project::new()
            .set(Project::name, "2")
            .create()
            .on(db)
            .await?,
        Project::new()
            .set(Project::name, "3")
            .create()
            .on(db)
            .await?,
    ];
    let habtm = dev.assoc(Dev::projects);
    assert_eq!(habtm.replace(&projects[..2]).on(db).await?, 2);
    assert_eq!(habtm.replace(&projects[1..]).on(db).await?, 1);
    assert_eq!(habtm.replace(&projects[1..]).on(db).await?, 0);
    assert_eq!(habtm.set_ids([projects[0].id]).on(db).await?, 1);
    Ok(())
}

async fn collection_is_the_loaded_type(db: &Db) -> Result<()> {
    let ann = Author::new()
        .set(Author::name, "coll")
        .create()
        .on(db)
        .await?;
    let books = ann.assoc(Author::books);
    let one = books
        .create(Book::new().set(Book::title, "1"))
        .on(db)
        .await?;

    let mut empty: Collection<author::books> = books.collection();
    assert!(!empty.loaded());
    assert_eq!(empty.size().on(db).await?, 1);
    let two = Book::new().set(Book::title, "2").create().on(db).await?;
    empty.append(two.clone());
    assert!(
        !empty.loaded(),
        "append does nothing before the rows are loaded"
    );

    let mut loaded: Collection<author::books> = books.load(db).await?;
    assert!(loaded.loaded());
    assert_eq!(loaded.len(), 1);
    loaded.append(two.clone());
    assert_eq!(loaded.ids(), vec![one.id, two.id]);
    assert!(books.contains(&one, db).await?);
    assert!(!books.contains(&two, db).await?);
    // The reads that are not about the owner's key go through `related`.
    assert_eq!(ann.related(Author::books).count().on(db).await?, 1);
    assert!(ann.related(Author::books).exists().on(db).await?);
    Ok(())
}

async fn set_ids_statements(db: &Db) -> Result<()> {
    let ann = Author::new()
        .set(Author::name, "ids")
        .create()
        .on(db)
        .await?;
    let b = Book::new().set(Book::title, "b").create().on(db).await?;
    let seen = Seen::on(db);
    ann.assoc(Author::books).set_ids([b.id]).on(db).await?;
    let statements = seen.take();
    assert_eq!(
        statements,
        [
            r#"SELECT "b7p_books"."id", "b7p_books"."author_id", "b7p_books"."title" FROM "b7p_books" WHERE "b7p_books"."id" IN (?)"#,
            r#"SELECT "b7p_books"."id", "b7p_books"."author_id", "b7p_books"."title" FROM "b7p_books" WHERE "b7p_books"."author_id" = ?"#,
            r#"UPDATE "b7p_books" SET "author_id" = ? WHERE "b7p_books"."id" = ?"#,
        ]
    );
    // Raw `i64` keys convert too (`K: Into<Key>`); the book already belongs to `ann`.
    seen.take();
    assert_eq!(
        ann.assoc(Author::books)
            .set_ids([*b.id.get()])
            .on(db)
            .await?,
        0
    );
    assert_eq!(
        seen.take().len(),
        2,
        "find_many and the current members; no write"
    );
    Ok(())
}

async fn every_check(db: &Db, ddl: &[&str]) -> Result<()> {
    drop_all(db).await?;
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    proxy_writers_take_db_last(db).await?;
    first_or_create_reports_created(db).await?;
    find_or_create_by_on_through_and_habtm(db).await?;
    replace_answers_links_added(db).await?;
    collection_is_the_loaded_type(db).await?;
    set_ids_statements(db).await?;
    drop_all(db).await
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    every_check(&db, &SQLITE_DDL).await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("b7p_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    every_check(&db, &POSTGRES_DDL).await
}
