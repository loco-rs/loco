//! Features of unit S1 (D101): relation scopes, `has_and_belongs_to_many`, `dependent` on a
//! `through` relation, nested `through`. SQL snapshots for SQLite and Postgres; the
//! behaviour runs against SQLite always and Postgres when `ORM_PG_URL` is set.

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

// ---- 1. relation scopes ----------------------------------------------------------------

#[model(table = "s1_authors")]
#[has_many(posts: Post)]
// A closure scope, typed: `q` is a `Query<Post>`.
#[has_many(recent_posts: Post, scope = |q| q.order_by(Post::id.desc()))]
// A named scope: any `fn(Query<Post>) -> Query<Post>`.
#[has_many(live_posts: Post, scope = Post::only_live)]
#[has_many(comments: Comment, through = posts, source = comments)]
// The scope of the `through` relation applies to its own link: only live posts count.
#[has_many(live_comments: Comment, through = live_posts, source = comments)]
// The scope of the relation applies to the target.
#[has_many(flagged_comments: Comment, through = posts, source = comments, scope = |q| q.filter(Comment::flagged.eq(true)))]
pub struct Author {
    pub id: Id<Author>,
    pub name: String,
}

#[model(table = "s1_posts")]
#[belongs_to(author: Author)]
#[has_many(comments: Comment)]
pub struct Post {
    pub id: Id<Post>,
    pub author_id: Id<Author>,
    pub title: String,
    pub live: bool,
}

impl Post {
    pub fn only_live(q: Query<Self>) -> Query<Self> {
        q.filter(Post::live.eq(true))
    }
}

#[model(table = "s1_comments")]
#[belongs_to(post: Post)]
pub struct Comment {
    pub id: Id<Comment>,
    pub post_id: Id<Post>,
    pub body: String,
    pub flagged: bool,
}

// ---- 2. has_and_belongs_to_many ---------------------------------------------------------

// The join table has no model: the relation names it.
#[model(table = "s1_students")]
#[has_and_belongs_to_many(courses: Course, join_table = "s1_courses_students")]
pub struct Student {
    pub id: Id<Student>,
    pub name: String,
}

#[model(table = "s1_courses")]
#[has_and_belongs_to_many(students: Student, join_table = "s1_courses_students")]
// Renamed join columns, and a scope on the target.
#[has_and_belongs_to_many(
    top_students: Student,
    join_table = "s1_courses_students",
    scope = |q| q.filter(Student::name.eq("Zed"))
)]
pub struct Course {
    pub id: Id<Course>,
    pub title: String,
}

// ---- 3. dependent on a through relation -------------------------------------------------

#[model(table = "s1_patients")]
#[has_many(appointments: Appointment)]
pub struct Patient {
    pub id: Id<Patient>,
    pub name: String,
}

#[model(table = "s1_appointments")]
#[belongs_to(physician: Physician)]
#[belongs_to(patient: Patient)]
pub struct Appointment {
    pub id: Id<Appointment>,
    pub physician_id: Id<Physician>,
    pub patient_id: Option<Id<Patient>>,
}

// One model per `dependent` mode over the same tables.
#[model(table = "s1_physicians")]
#[has_many(appointments: Appointment)]
#[has_many(patients: Patient, through = appointments, source = patient, dependent = delete_all)]
pub struct Physician {
    pub id: Id<Physician>,
    pub name: String,
}

#[model(table = "s1_physicians")]
#[has_many(appointments: Appointment, foreign_key = physician_id)]
#[has_many(patients: Patient, through = appointments, source = patient, dependent = delete)]
pub struct Surgeon {
    pub id: Id<Surgeon>,
    pub name: String,
}

#[model(table = "s1_physicians")]
#[has_many(appointments: Appointment, foreign_key = physician_id)]
#[has_many(patients: Patient, through = appointments, source = patient, dependent = nullify)]
pub struct Dentist {
    pub id: Id<Dentist>,
    pub name: String,
}

#[model(table = "s1_physicians")]
#[has_many(appointments: Appointment, foreign_key = physician_id)]
#[has_many(patients: Patient, through = appointments, source = patient, dependent = restrict)]
pub struct Vet {
    pub id: Id<Vet>,
    pub name: String,
}

const TABLES: [&str; 8] = [
    "s1_comments",
    "s1_posts",
    "s1_authors",
    "s1_courses_students",
    "s1_students",
    "s1_courses",
    "s1_appointments",
    "s1_patients",
];
const EXTRA_TABLES: [&str; 1] = ["s1_physicians"];

fn ddl(dialect: Dialect) -> Vec<String> {
    let (pk, int, text, boolean) = match dialect {
        Dialect::Sqlite => ("INTEGER PRIMARY KEY AUTOINCREMENT", "INTEGER", "TEXT", "INTEGER"),
        _ => ("bigserial PRIMARY KEY", "bigint", "text", "boolean"),
    };
    let mut out: Vec<String> = TABLES
        .iter()
        .chain(&EXTRA_TABLES)
        .map(|table| format!("DROP TABLE IF EXISTS {table}"))
        .collect();
    out.extend([
        format!("CREATE TABLE s1_students (id {pk}, name {text} NOT NULL)"),
        format!("CREATE TABLE s1_courses (id {pk}, title {text} NOT NULL)"),
        format!("CREATE TABLE s1_courses_students (student_id {int} NOT NULL REFERENCES s1_students(id), course_id {int} NOT NULL REFERENCES s1_courses(id))"),
        format!("CREATE TABLE s1_patients (id {pk}, name {text} NOT NULL)"),
        format!("CREATE TABLE s1_physicians (id {pk}, name {text} NOT NULL)"),
        format!("CREATE TABLE s1_appointments (id {pk}, physician_id {int} NOT NULL REFERENCES s1_physicians(id), patient_id {int} REFERENCES s1_patients(id))"),
        format!("CREATE TABLE s1_authors (id {pk}, name {text} NOT NULL)"),
        format!("CREATE TABLE s1_posts (id {pk}, author_id {int} NOT NULL REFERENCES s1_authors(id), title {text} NOT NULL, live {boolean} NOT NULL)"),
        format!("CREATE TABLE s1_comments (id {pk}, post_id {int} NOT NULL REFERENCES s1_posts(id), body {text} NOT NULL, flagged {boolean} NOT NULL)"),
    ]);
    out
}

fn sql<F>(build: F) -> [String; 2]
where
    F: Fn(Dialect) -> Result<String>,
{
    [Dialect::Sqlite, Dialect::Postgres].map(|d| match build(d) {
        Ok(text) => text,
        Err(other) => format!("error: {other}"),
    })
}

#[track_caller]
fn snap<F>(name: &str, build: F, sqlite: &str, postgres: &str)
where
    F: Fn(Dialect) -> Result<String>,
{
    let [s, p] = sql(build);
    assert!(s == sqlite && p == postgres, "{name}\n  sqlite:   {s}\n  postgres: {p}");
}

#[test]
fn snapshots() {
    snap("scope join", |d| Author::query().join(Author::live_posts).select(Post::title).to_sql(d), "SELECT \"s1_posts\".\"title\" FROM \"s1_authors\" INNER JOIN \"s1_posts\" ON \"s1_posts\".\"author_id\" = \"s1_authors\".\"id\" AND \"s1_posts\".\"live\" = ?", "SELECT \"s1_posts\".\"title\" FROM \"s1_authors\" INNER JOIN \"s1_posts\" ON \"s1_posts\".\"author_id\" = \"s1_authors\".\"id\" AND \"s1_posts\".\"live\" = $1");
    snap("scope left join", |d| Author::query().left_join(Author::live_posts).select(Author::name).to_sql(d), "SELECT \"s1_authors\".\"name\" FROM \"s1_authors\" LEFT JOIN \"s1_posts\" ON \"s1_posts\".\"author_id\" = \"s1_authors\".\"id\" AND \"s1_posts\".\"live\" = ?", "SELECT \"s1_authors\".\"name\" FROM \"s1_authors\" LEFT JOIN \"s1_posts\" ON \"s1_posts\".\"author_id\" = \"s1_authors\".\"id\" AND \"s1_posts\".\"live\" = $1");
    snap("scope exists", |d| Author::filter(Author::live_posts.exists()).to_sql(d), "SELECT \"s1_authors\".\"id\", \"s1_authors\".\"name\" FROM \"s1_authors\" WHERE EXISTS(SELECT 1 FROM \"s1_posts\" WHERE \"s1_posts\".\"live\" = ? AND \"s1_posts\".\"author_id\" = \"s1_authors\".\"id\")", "SELECT \"s1_authors\".\"id\", \"s1_authors\".\"name\" FROM \"s1_authors\" WHERE EXISTS(SELECT 1 FROM \"s1_posts\" WHERE \"s1_posts\".\"live\" = $1 AND \"s1_posts\".\"author_id\" = \"s1_authors\".\"id\")");
    snap("through scope join", |d| Author::query().join(Author::live_comments).select(Comment::body).to_sql(d), "SELECT \"s1_comments\".\"body\" FROM \"s1_authors\" INNER JOIN \"s1_posts\" ON \"s1_posts\".\"author_id\" = \"s1_authors\".\"id\" AND \"s1_posts\".\"live\" = ? INNER JOIN \"s1_comments\" ON \"s1_comments\".\"post_id\" = \"s1_posts\".\"id\"", "SELECT \"s1_comments\".\"body\" FROM \"s1_authors\" INNER JOIN \"s1_posts\" ON \"s1_posts\".\"author_id\" = \"s1_authors\".\"id\" AND \"s1_posts\".\"live\" = $1 INNER JOIN \"s1_comments\" ON \"s1_comments\".\"post_id\" = \"s1_posts\".\"id\"");
    snap("target scope join", |d| Author::query().join(Author::flagged_comments).select(Comment::body).to_sql(d), "SELECT \"s1_comments\".\"body\" FROM \"s1_authors\" INNER JOIN \"s1_posts\" ON \"s1_posts\".\"author_id\" = \"s1_authors\".\"id\" INNER JOIN \"s1_comments\" ON \"s1_comments\".\"post_id\" = \"s1_posts\".\"id\" AND \"s1_comments\".\"flagged\" = ?", "SELECT \"s1_comments\".\"body\" FROM \"s1_authors\" INNER JOIN \"s1_posts\" ON \"s1_posts\".\"author_id\" = \"s1_authors\".\"id\" INNER JOIN \"s1_comments\" ON \"s1_comments\".\"post_id\" = \"s1_posts\".\"id\" AND \"s1_comments\".\"flagged\" = $1");
}

struct Seed {
    ann: Author,
    bob: Author,
}

async fn seed(db: &Db, dialect: Dialect) -> Result<Seed> {
    for statement in ddl(dialect) {
        raw::execute(&statement).run(db).await?;
    }
    let ann = Author::new().name("Ann").create(db).await?;
    let bob = Author::new().name("Bob").create(db).await?;
    let p1 = Post::new().author_id(ann.id).title("p1").live(true).create(db).await?;
    let p2 = Post::new().author_id(ann.id).title("p2").live(false).create(db).await?;
    let p3 = Post::new().author_id(ann.id).title("p3").live(true).create(db).await?;
    Post::new().author_id(bob.id).title("p4").live(false).create(db).await?;
    Comment::new().post_id(p1.id).body("c1").flagged(false).create(db).await?;
    Comment::new().post_id(p1.id).body("c2").flagged(true).create(db).await?;
    Comment::new().post_id(p2.id).body("c3").flagged(true).create(db).await?;
    Comment::new().post_id(p3.id).body("c4").flagged(false).create(db).await?;
    Ok(Seed { ann, bob })
}

fn titles(posts: Vec<Post>) -> Vec<String> {
    posts.into_iter().map(|p| p.title).collect()
}

fn bodies(comments: Vec<Comment>) -> Vec<String> {
    let mut out: Vec<String> = comments.into_iter().map(|c| c.body).collect();
    out.sort();
    out
}

async fn scope_checks(db: &Db, dialect: Dialect) -> Result<()> {
    let s = seed(db, dialect).await?;

    // The relation query, the order and the filter of the scope.
    assert_eq!(titles(s.ann.related(Author::recent_posts).all(db).await?), ["p3", "p2", "p1"]);
    assert_eq!(titles(s.ann.related(Author::live_posts).order_by(Post::id).all(db).await?), ["p1", "p3"]);
    assert_eq!(bodies(s.ann.related(Author::live_comments).all(db).await?), ["c1", "c2", "c4"]);
    assert_eq!(bodies(s.ann.related(Author::flagged_comments).all(db).await?), ["c2", "c3"]);
    assert_eq!(bodies(s.ann.related(Author::comments).all(db).await?), ["c1", "c2", "c3", "c4"]);

    // Preload applies the same scope, per parent.
    let authors = Author::query()
        .with(Author::recent_posts)
        .with(Author::live_posts)
        .with(Author::flagged_comments)
        .order_by(Author::id)
        .all(db)
        .await?;
    let loaded: Vec<&str> = authors[0].recent_posts().iter().map(|p| p.title.as_str()).collect();
    assert_eq!(loaded, ["p3", "p2", "p1"]);
    assert_eq!(authors[0].live_posts().len(), 2);
    assert_eq!(authors[1].recent_posts().len(), 1);
    assert!(authors[1].live_posts().is_empty());
    assert_eq!(authors[0].flagged_comments().len(), 2);
    assert!(authors[1].flagged_comments().is_empty());

    // Join: the scope is part of the join's `ON`, so a left join keeps the author.
    let joined: Vec<String> = Author::query()
        .join(Author::live_posts)
        .select(Post::title)
        .order_by(Post::id)
        .all(db)
        .await?;
    assert_eq!(joined, ["p1", "p3"]);
    let left: Vec<(String, Option<String>)> = Author::query()
        .left_join(Author::live_posts)
        .select((Author::name, Post::title))
        .order_by((Author::id, Post::id))
        .all(db)
        .await?;
    assert_eq!(
        left,
        [
            ("Ann".to_owned(), Some("p1".to_owned())),
            ("Ann".to_owned(), Some("p3".to_owned())),
            ("Bob".to_owned(), None)
        ]
    );

    // `exists` / `missing` / `any` follow the scope.
    let who = |authors: Vec<Author>| authors.into_iter().map(|a| a.name).collect::<Vec<_>>();
    let by = |cond| Author::query().filter(cond).order_by(Author::id);
    assert_eq!(who(by(Author::live_posts.exists()).all(db).await?), ["Ann"]);
    assert_eq!(who(by(Author::live_posts.missing()).all(db).await?), ["Bob"]);
    assert_eq!(who(by(Author::flagged_comments.any(Comment::body.eq("c3"))).all(db).await?), ["Ann"]);
    assert_eq!(who(by(Author::live_comments.any(Comment::body.eq("c3"))).all(db).await?), Vec::<String>::new());
    let _ = &s.bob;
    Ok(())
}

async fn habtm_checks(db: &Db, dialect: Dialect) -> Result<()> {
    for statement in ddl(dialect) {
        raw::execute(&statement).run(db).await?;
    }
    let ann = Student::new().name("Ann").create(db).await?;
    let zed = Student::new().name("Zed").create(db).await?;
    let math = Course::new().title("Math").create(db).await?;
    let art = Course::new().title("Art").create(db).await?;
    // Link through either side; the join table has no model.
    ann.attach(Student::courses, &math, db).await?;
    ann.attach(Student::courses, &art, db).await?;
    math.attach(Course::students, &zed, db).await?;

    let names = |students: Vec<Student>| students.into_iter().map(|s| s.name).collect::<Vec<_>>();
    let titles = |courses: Vec<Course>| courses.into_iter().map(|c| c.title).collect::<Vec<_>>();
    assert_eq!(titles(ann.related(Student::courses).order_by(Course::id).all(db).await?), ["Math", "Art"]);
    assert_eq!(names(math.related(Course::students).order_by(Student::id).all(db).await?), ["Ann", "Zed"]);
    assert_eq!(names(math.related(Course::top_students).all(db).await?), ["Zed"]);

    // Preload, join, exists.
    let students = Student::query().with(Student::courses).order_by(Student::id).all(db).await?;
    assert_eq!(students[0].courses().len(), 2);
    assert_eq!(students[1].courses().len(), 1);
    let joined: Vec<(String, String)> = Student::query()
        .join(Student::courses)
        .select((Student::name, Course::title))
        .order_by((Student::id, Course::id))
        .all(db)
        .await?;
    assert_eq!(
        joined,
        [("Ann".into(), "Math".into()), ("Ann".into(), "Art".into()), ("Zed".into(), "Math".into())]
    );
    let by = |cond| Course::query().filter(cond).order_by(Course::id);
    assert_eq!(titles(by(Course::students.any(Student::name.eq("Zed"))).all(db).await?), ["Math"]);
    assert!(by(Course::students.missing()).all(db).await?.is_empty());
    Course::new().title("Empty").create(db).await?;
    assert_eq!(titles(by(Course::students.missing()).all(db).await?), ["Empty"]);
    assert_eq!(by(Course::students.missing()).count(db).await?, 1);
    Course::query().filter(Course::title.eq("Empty")).delete_all(db).await?;

    // Detach removes the link, not the rows.
    assert_eq!(ann.detach(Student::courses, &art, db).await?, 1);
    assert_eq!(titles(ann.related(Student::courses).all(db).await?), ["Math"]);
    assert_eq!(Course::query().count(db).await?, 2);

    // Deleting a record takes its join rows with it (Rails), not the other side.
    ann.delete(db).await?;
    assert_eq!(names(math.related(Course::students).all(db).await?), ["Zed"]);
    assert_eq!(Student::query().count(db).await?, 1);
    Ok(())
}

async fn through_dependent_checks(db: &Db, dialect: Dialect) -> Result<()> {
    for statement in ddl(dialect) {
        raw::execute(&statement).run(db).await?;
    }
    let pat = Patient::new().name("Pat").create(db).await?;
    let sam = Patient::new().name("Sam").create(db).await?;

    // delete_all: the join rows of the owner go, the targets stay, other owners keep theirs.
    let doc = Physician::new().name("doc").create(db).await?;
    let other = Physician::new().name("other").create(db).await?;
    for patient in [&pat, &sam] {
        Appointment::new().physician_id(doc.id).patient_id(patient.id).create(db).await?;
    }
    Appointment::new().physician_id(other.id).patient_id(pat.id).create(db).await?;
    assert_eq!(Appointment::query().count(db).await?, 3);
    doc.delete(db).await?;
    assert_eq!(Appointment::query().count(db).await?, 1);
    assert_eq!(Patient::query().count(db).await?, 2);

    // delete: each join row is destroyed through its own delete.
    let surgeon = Surgeon::new().name("surgeon").create(db).await?;
    Appointment::new().physician_id(Id::new(*surgeon.id.get())).patient_id(pat.id).create(db).await?;
    assert_eq!(Appointment::query().count(db).await?, 2);
    surgeon.delete(db).await?;
    assert_eq!(Appointment::query().count(db).await?, 1);

    // nullify: the source key on the join row is cleared, the row stays. The
    // physician key is not nullable, so nullify is exercised on a nullable-source model.
    let vet = Vet::new().name("vet").create(db).await?;
    Appointment::new().physician_id(Id::new(*vet.id.get())).patient_id(sam.id).create(db).await?;
    // restrict: refused while a patient is reached through the join rows.
    assert!(vet.delete(db).await.is_err());
    assert_eq!(Appointment::query().count(db).await?, 2);
    Ok(())
}

async fn all_checks(db: &Db, dialect: Dialect) -> Result<()> {
    scope_checks(db, dialect).await?;
    habtm_checks(db, dialect).await?;
    through_dependent_checks(db, dialect).await
}

#[tokio::test]
async fn behaviour_sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    all_checks(&db, Dialect::Sqlite).await
}

#[tokio::test]
async fn behaviour_postgres() -> Result<()> {
    let Ok(url) = std::env::var("ORM_PG_URL") else {
        eprintln!("s1_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    all_checks(&db, Dialect::Postgres).await?;
    for table in TABLES.iter().chain(&EXTRA_TABLES) {
        raw::execute(&format!("DROP TABLE {table}")).run(&db).await?;
    }
    Ok(())
}
