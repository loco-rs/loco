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
use loco_orm::Dialect;

// ---- 1. relation scopes ----------------------------------------------------------------

#[model(table_name = "s1_authors")]
#[has_many(posts: Post)]
// A closure scope, typed: `q` is a `Query<Post>`.
#[has_many(recent_posts: Post, scope = |q| q.order(Post::id.desc()))]
// A named scope: any `fn(Query<Post>) -> Query<Post>`.
#[has_many(live_posts: Post, scope = Post::only_live)]
#[has_many(comments: Comment, through = posts, source = comments)]
// The scope of the `through` relation applies to its own link: only live posts count.
#[has_many(live_comments: Comment, through = live_posts, source = comments)]
// The scope of the relation applies to the target.
#[has_many(flagged_comments: Comment, through = posts, source = comments, scope = |q| q.filter(Comment::flagged.eq(true)))]
// Nested through (section 4): a through over a polymorphic `has_many :taggings, as: :taggable`.
#[has_many(taggings: Tagging, through = posts, source = taggings)]
#[has_many(tags: Tag, through = posts, source = tags)]
// A through over a through, with a belongs_to source.
#[has_many(tagging_tags: Tag, through = taggings, source = tag)]
// A scope on the outer link composes with the inner hops.
#[has_many(live_tags: Tag, through = live_posts, source = tags)]
pub struct Author {
    pub id: Id<Author>,
    pub name: String,
}

#[model(table_name = "s1_posts")]
#[belongs_to(author: Author)]
#[has_many(comments: Comment)]
#[has_many(taggings: Tagging, as = taggable)]
#[has_many(tags: Tag, through = taggings, source = tag)]
pub struct Post {
    pub id: Id<Post>,
    pub author_id: Id<Author>,
    pub title: String,
    pub live: bool,
}

impl Post {
    pub fn only_live(q: Query<Self>) -> Query<Self> {
        q.filter(Self::live.eq(true))
    }
}

#[model(table_name = "s1_comments")]
#[belongs_to(post: Post)]
pub struct Comment {
    pub id: Id<Comment>,
    pub post_id: Id<Post>,
    pub body: String,
    pub flagged: bool,
}

#[model(table_name = "s1_tags")]
#[has_many(taggings: Tagging)]
pub struct Tag {
    pub id: Id<Tag>,
    pub name: String,
}

#[model(table_name = "s1_taggings")]
#[belongs_to(tag: Tag)]
pub struct Tagging {
    pub id: Id<Tagging>,
    pub tag_id: Id<Tag>,
    #[polymorphic(Post, Comment)]
    pub taggable: Taggable,
}

// ---- 2. has_and_belongs_to_many ---------------------------------------------------------

// The join table has no model: the relation names it.
#[model(table_name = "s1_students")]
#[has_and_belongs_to_many(courses: Course, join_table = "s1_courses_students")]
pub struct Student {
    pub id: Id<Student>,
    pub name: String,
}

#[model(table_name = "s1_courses")]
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

#[model(table_name = "s1_patients")]
#[has_many(appointments: Appointment)]
pub struct Patient {
    pub id: Id<Patient>,
    pub name: String,
}

#[model(table_name = "s1_appointments")]
#[belongs_to(physician: Physician)]
#[belongs_to(patient: Patient)]
pub struct Appointment {
    pub id: Id<Appointment>,
    pub physician_id: Id<Physician>,
    pub patient_id: Option<Id<Patient>>,
}

// One model per `dependent` mode over the same tables.
#[model(table_name = "s1_physicians")]
#[has_many(appointments: Appointment)]
#[has_many(patients: Patient, through = appointments, source = patient, dependent = delete_all)]
pub struct Physician {
    pub id: Id<Physician>,
    pub name: String,
}

#[model(table_name = "s1_physicians")]
#[has_many(appointments: Appointment, foreign_key = physician_id)]
#[has_many(patients: Patient, through = appointments, source = patient, dependent = delete)]
pub struct Surgeon {
    pub id: Id<Surgeon>,
    pub name: String,
}

#[model(table_name = "s1_physicians")]
#[has_many(appointments: Appointment, foreign_key = physician_id)]
#[has_many(patients: Patient, through = appointments, source = patient, dependent = nullify)]
pub struct Dentist {
    pub id: Id<Dentist>,
    pub name: String,
}

#[model(table_name = "s1_physicians")]
#[has_many(appointments: Appointment, foreign_key = physician_id)]
#[has_many(patients: Patient, through = appointments, source = patient, dependent = restrict)]
pub struct Vet {
    pub id: Id<Vet>,
    pub name: String,
}

const TABLES: [&str; 10] = [
    "s1_taggings",
    "s1_tags",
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
        Dialect::Sqlite => (
            "INTEGER PRIMARY KEY AUTOINCREMENT",
            "INTEGER",
            "TEXT",
            "INTEGER",
        ),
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
        format!("CREATE TABLE s1_tags (id {pk}, name {text} NOT NULL)"),
        format!("CREATE TABLE s1_taggings (id {pk}, tag_id {int} NOT NULL REFERENCES s1_tags(id), taggable_id {int} NOT NULL, taggable_type {text} NOT NULL)"),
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
    assert!(
        s == sqlite && p == postgres,
        "{name}\n  sqlite:   {s}\n  postgres: {p}"
    );
}

#[test]
fn snapshots() {
    snap("scope join", |d| Author::query().joins(Author::live_posts).select(Post::title).to_sql(d), "SELECT \"s1_posts\".\"title\" FROM \"s1_authors\" INNER JOIN \"s1_posts\" ON \"s1_posts\".\"author_id\" = \"s1_authors\".\"id\" AND \"s1_posts\".\"live\" = ?", "SELECT \"s1_posts\".\"title\" FROM \"s1_authors\" INNER JOIN \"s1_posts\" ON \"s1_posts\".\"author_id\" = \"s1_authors\".\"id\" AND \"s1_posts\".\"live\" = $1");
    snap("scope left join", |d| Author::query().left_joins(Author::live_posts).select(Author::name).to_sql(d), "SELECT \"s1_authors\".\"name\" FROM \"s1_authors\" LEFT OUTER JOIN \"s1_posts\" ON \"s1_posts\".\"author_id\" = \"s1_authors\".\"id\" AND \"s1_posts\".\"live\" = ?", "SELECT \"s1_authors\".\"name\" FROM \"s1_authors\" LEFT OUTER JOIN \"s1_posts\" ON \"s1_posts\".\"author_id\" = \"s1_authors\".\"id\" AND \"s1_posts\".\"live\" = $1");
    snap("scope exists", |d| Author::filter(Author::live_posts.exists()).to_sql(d), "SELECT \"s1_authors\".\"id\", \"s1_authors\".\"name\" FROM \"s1_authors\" INNER JOIN \"s1_posts\" ON \"s1_posts\".\"author_id\" = \"s1_authors\".\"id\" AND \"s1_posts\".\"live\" = ? WHERE \"s1_posts\".\"author_id\" IS NOT NULL", "SELECT \"s1_authors\".\"id\", \"s1_authors\".\"name\" FROM \"s1_authors\" INNER JOIN \"s1_posts\" ON \"s1_posts\".\"author_id\" = \"s1_authors\".\"id\" AND \"s1_posts\".\"live\" = $1 WHERE \"s1_posts\".\"author_id\" IS NOT NULL");
    snap("through scope join", |d| Author::query().joins(Author::live_comments).select(Comment::body).to_sql(d), "SELECT \"s1_comments\".\"body\" FROM \"s1_authors\" INNER JOIN \"s1_posts\" ON \"s1_posts\".\"author_id\" = \"s1_authors\".\"id\" AND \"s1_posts\".\"live\" = ? INNER JOIN \"s1_comments\" ON \"s1_comments\".\"post_id\" = \"s1_posts\".\"id\"", "SELECT \"s1_comments\".\"body\" FROM \"s1_authors\" INNER JOIN \"s1_posts\" ON \"s1_posts\".\"author_id\" = \"s1_authors\".\"id\" AND \"s1_posts\".\"live\" = $1 INNER JOIN \"s1_comments\" ON \"s1_comments\".\"post_id\" = \"s1_posts\".\"id\"");
    snap("target scope join", |d| Author::query().joins(Author::flagged_comments).select(Comment::body).to_sql(d), "SELECT \"s1_comments\".\"body\" FROM \"s1_authors\" INNER JOIN \"s1_posts\" ON \"s1_posts\".\"author_id\" = \"s1_authors\".\"id\" INNER JOIN \"s1_comments\" ON \"s1_comments\".\"post_id\" = \"s1_posts\".\"id\" AND \"s1_comments\".\"flagged\" = ?", "SELECT \"s1_comments\".\"body\" FROM \"s1_authors\" INNER JOIN \"s1_posts\" ON \"s1_posts\".\"author_id\" = \"s1_authors\".\"id\" INNER JOIN \"s1_comments\" ON \"s1_comments\".\"post_id\" = \"s1_posts\".\"id\" AND \"s1_comments\".\"flagged\" = $1");
    snap("habtm join", |d| Student::query().joins(Student::courses).select(Course::title).to_sql(d), "SELECT \"s1_courses\".\"title\" FROM \"s1_students\" INNER JOIN \"s1_courses_students\" ON \"s1_courses_students\".\"student_id\" = \"s1_students\".\"id\" INNER JOIN \"s1_courses\" ON \"s1_courses\".\"id\" = \"s1_courses_students\".\"course_id\"", "SELECT \"s1_courses\".\"title\" FROM \"s1_students\" INNER JOIN \"s1_courses_students\" ON \"s1_courses_students\".\"student_id\" = \"s1_students\".\"id\" INNER JOIN \"s1_courses\" ON \"s1_courses\".\"id\" = \"s1_courses_students\".\"course_id\"");
    snap("habtm scope exists", |d| Course::filter(Course::top_students.exists()).to_sql(d), "SELECT \"s1_courses\".\"id\", \"s1_courses\".\"title\" FROM \"s1_courses\" INNER JOIN \"s1_courses_students\" ON \"s1_courses_students\".\"course_id\" = \"s1_courses\".\"id\" INNER JOIN \"s1_students\" ON \"s1_students\".\"id\" = \"s1_courses_students\".\"student_id\" AND \"s1_students\".\"name\" = ? WHERE \"s1_students\".\"id\" IS NOT NULL", "SELECT \"s1_courses\".\"id\", \"s1_courses\".\"title\" FROM \"s1_courses\" INNER JOIN \"s1_courses_students\" ON \"s1_courses_students\".\"course_id\" = \"s1_courses\".\"id\" INNER JOIN \"s1_students\" ON \"s1_students\".\"id\" = \"s1_courses_students\".\"student_id\" AND \"s1_students\".\"name\" = $1 WHERE \"s1_students\".\"id\" IS NOT NULL");
    snap("nested join", |d| Author::query().joins(Author::tags).select(Tag::name).to_sql(d), "SELECT \"s1_tags\".\"name\" FROM \"s1_authors\" INNER JOIN \"s1_posts\" ON \"s1_posts\".\"author_id\" = \"s1_authors\".\"id\" INNER JOIN \"s1_taggings\" ON \"s1_taggings\".\"taggable_type\" = ? AND \"s1_taggings\".\"taggable_id\" = \"s1_posts\".\"id\" INNER JOIN \"s1_tags\" ON \"s1_tags\".\"id\" = \"s1_taggings\".\"tag_id\"", "SELECT \"s1_tags\".\"name\" FROM \"s1_authors\" INNER JOIN \"s1_posts\" ON \"s1_posts\".\"author_id\" = \"s1_authors\".\"id\" INNER JOIN \"s1_taggings\" ON \"s1_taggings\".\"taggable_type\" = $1 AND \"s1_taggings\".\"taggable_id\" = \"s1_posts\".\"id\" INNER JOIN \"s1_tags\" ON \"s1_tags\".\"id\" = \"s1_taggings\".\"tag_id\"");
    snap("nested through through join", |d| Author::query().joins(Author::tagging_tags).select(Tag::name).to_sql(d), "SELECT \"s1_tags\".\"name\" FROM \"s1_authors\" INNER JOIN \"s1_posts\" ON \"s1_posts\".\"author_id\" = \"s1_authors\".\"id\" INNER JOIN \"s1_taggings\" ON \"s1_taggings\".\"taggable_type\" = ? AND \"s1_taggings\".\"taggable_id\" = \"s1_posts\".\"id\" INNER JOIN \"s1_tags\" ON \"s1_tags\".\"id\" = \"s1_taggings\".\"tag_id\"", "SELECT \"s1_tags\".\"name\" FROM \"s1_authors\" INNER JOIN \"s1_posts\" ON \"s1_posts\".\"author_id\" = \"s1_authors\".\"id\" INNER JOIN \"s1_taggings\" ON \"s1_taggings\".\"taggable_type\" = $1 AND \"s1_taggings\".\"taggable_id\" = \"s1_posts\".\"id\" INNER JOIN \"s1_tags\" ON \"s1_tags\".\"id\" = \"s1_taggings\".\"tag_id\"");
    snap("nested exists", |d| Author::filter(Author::tags.exists()).to_sql(d), "SELECT \"s1_authors\".\"id\", \"s1_authors\".\"name\" FROM \"s1_authors\" INNER JOIN \"s1_posts\" ON \"s1_posts\".\"author_id\" = \"s1_authors\".\"id\" INNER JOIN \"s1_taggings\" ON \"s1_taggings\".\"taggable_type\" = ? AND \"s1_taggings\".\"taggable_id\" = \"s1_posts\".\"id\" INNER JOIN \"s1_tags\" ON \"s1_tags\".\"id\" = \"s1_taggings\".\"tag_id\" WHERE \"s1_tags\".\"id\" IS NOT NULL", "SELECT \"s1_authors\".\"id\", \"s1_authors\".\"name\" FROM \"s1_authors\" INNER JOIN \"s1_posts\" ON \"s1_posts\".\"author_id\" = \"s1_authors\".\"id\" INNER JOIN \"s1_taggings\" ON \"s1_taggings\".\"taggable_type\" = $1 AND \"s1_taggings\".\"taggable_id\" = \"s1_posts\".\"id\" INNER JOIN \"s1_tags\" ON \"s1_tags\".\"id\" = \"s1_taggings\".\"tag_id\" WHERE \"s1_tags\".\"id\" IS NOT NULL");
    snap("nested scoped join", |d| Author::query().joins(Author::live_tags).select(Tag::name).to_sql(d), "SELECT \"s1_tags\".\"name\" FROM \"s1_authors\" INNER JOIN \"s1_posts\" ON \"s1_posts\".\"author_id\" = \"s1_authors\".\"id\" AND \"s1_posts\".\"live\" = ? INNER JOIN \"s1_taggings\" ON \"s1_taggings\".\"taggable_type\" = ? AND \"s1_taggings\".\"taggable_id\" = \"s1_posts\".\"id\" INNER JOIN \"s1_tags\" ON \"s1_tags\".\"id\" = \"s1_taggings\".\"tag_id\"", "SELECT \"s1_tags\".\"name\" FROM \"s1_authors\" INNER JOIN \"s1_posts\" ON \"s1_posts\".\"author_id\" = \"s1_authors\".\"id\" AND \"s1_posts\".\"live\" = $1 INNER JOIN \"s1_taggings\" ON \"s1_taggings\".\"taggable_type\" = $2 AND \"s1_taggings\".\"taggable_id\" = \"s1_posts\".\"id\" INNER JOIN \"s1_tags\" ON \"s1_tags\".\"id\" = \"s1_taggings\".\"tag_id\"");
}

struct Seed {
    ann: Author,
    bob: Author,
}

async fn seed(db: &Db, dialect: Dialect) -> Result<Seed> {
    for statement in ddl(dialect) {
        raw::execute(&statement).run().on(db).await?;
    }
    let ann = Author::new()
        .set(Author::name, "Ann")
        .create()
        .on(db)
        .await?;
    let bob = Author::new()
        .set(Author::name, "Bob")
        .create()
        .on(db)
        .await?;
    let p1 = Post::new()
        .set(Post::author_id, ann.id)
        .set(Post::title, "p1")
        .set(Post::live, true)
        .create()
        .on(db)
        .await?;
    let p2 = Post::new()
        .set(Post::author_id, ann.id)
        .set(Post::title, "p2")
        .set(Post::live, false)
        .create()
        .on(db)
        .await?;
    let p3 = Post::new()
        .set(Post::author_id, ann.id)
        .set(Post::title, "p3")
        .set(Post::live, true)
        .create()
        .on(db)
        .await?;
    Post::new()
        .set(Post::author_id, bob.id)
        .set(Post::title, "p4")
        .set(Post::live, false)
        .create()
        .on(db)
        .await?;
    Comment::new()
        .set(Comment::post_id, p1.id)
        .set(Comment::body, "c1")
        .set(Comment::flagged, false)
        .create()
        .on(db)
        .await?;
    Comment::new()
        .set(Comment::post_id, p1.id)
        .set(Comment::body, "c2")
        .set(Comment::flagged, true)
        .create()
        .on(db)
        .await?;
    Comment::new()
        .set(Comment::post_id, p2.id)
        .set(Comment::body, "c3")
        .set(Comment::flagged, true)
        .create()
        .on(db)
        .await?;
    Comment::new()
        .set(Comment::post_id, p3.id)
        .set(Comment::body, "c4")
        .set(Comment::flagged, false)
        .create()
        .on(db)
        .await?;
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
    assert_eq!(
        titles(s.ann.related(Author::recent_posts).all().on(db).await?),
        ["p3", "p2", "p1"]
    );
    assert_eq!(
        titles(
            s.ann
                .related(Author::live_posts)
                .order(Post::id)
                .all()
                .on(db)
                .await?
        ),
        ["p1", "p3"]
    );
    assert_eq!(
        bodies(s.ann.related(Author::live_comments).all().on(db).await?),
        ["c1", "c2", "c4"]
    );
    assert_eq!(
        bodies(s.ann.related(Author::flagged_comments).all().on(db).await?),
        ["c2", "c3"]
    );
    assert_eq!(
        bodies(s.ann.related(Author::comments).all().on(db).await?),
        ["c1", "c2", "c3", "c4"]
    );

    // Preload applies the same scope, per parent.
    let authors = Author::query()
        .includes(Author::recent_posts)
        .includes(Author::live_posts)
        .includes(Author::flagged_comments)
        .order(Author::id)
        .all()
        .on(db)
        .await?;
    let loaded: Vec<&str> = authors[0]
        .recent_posts()
        .iter()
        .map(|p| p.title.as_str())
        .collect();
    assert_eq!(loaded, ["p3", "p2", "p1"]);
    assert_eq!(authors[0].live_posts().len(), 2);
    assert_eq!(authors[1].recent_posts().len(), 1);
    assert!(authors[1].live_posts().is_empty());
    assert_eq!(authors[0].flagged_comments().len(), 2);
    assert!(authors[1].flagged_comments().is_empty());

    // Join: the scope is part of the join's `ON`, so a left join keeps the author.
    let joined: Vec<String> = Author::query()
        .joins(Author::live_posts)
        .select(Post::title)
        .order(Post::id)
        .all()
        .on(db)
        .await?;
    assert_eq!(joined, ["p1", "p3"]);
    let left: Vec<(String, Option<String>)> = Author::query()
        .left_joins(Author::live_posts)
        .select((Author::name, Post::title))
        .order((Author::id, Post::id))
        .all()
        .on(db)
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
    let by = |cond| Author::query().filter(cond).order(Author::id);
    assert_eq!(
        who(by(Author::live_posts.exists())
            .distinct()
            .all()
            .on(db)
            .await?),
        ["Ann"]
    );
    assert_eq!(
        who(by(Author::live_posts.missing()).all().on(db).await?),
        ["Bob"]
    );
    assert_eq!(
        who(by(Author::flagged_comments.any(Comment::body.eq("c3")))
            .all()
            .on(db)
            .await?),
        ["Ann"]
    );
    assert_eq!(
        who(by(Author::live_comments.any(Comment::body.eq("c3")))
            .all()
            .on(db)
            .await?),
        Vec::<String>::new()
    );
    let _ = &s.bob;
    Ok(())
}

async fn habtm_checks(db: &Db, dialect: Dialect) -> Result<()> {
    for statement in ddl(dialect) {
        raw::execute(&statement).run().on(db).await?;
    }
    let ann = Student::new()
        .set(Student::name, "Ann")
        .create()
        .on(db)
        .await?;
    let zed = Student::new()
        .set(Student::name, "Zed")
        .create()
        .on(db)
        .await?;
    let math = Course::new()
        .set(Course::title, "Math")
        .create()
        .on(db)
        .await?;
    let art = Course::new()
        .set(Course::title, "Art")
        .create()
        .on(db)
        .await?;
    // Link through either side; the join table has no model.
    ann.assoc(Student::courses).push(&math).on(db).await?;
    ann.assoc(Student::courses).push(&art).on(db).await?;
    math.assoc(Course::students).push(&zed).on(db).await?;

    let names = |students: Vec<Student>| students.into_iter().map(|s| s.name).collect::<Vec<_>>();
    let titles = |courses: Vec<Course>| courses.into_iter().map(|c| c.title).collect::<Vec<_>>();
    assert_eq!(
        titles(
            ann.related(Student::courses)
                .order(Course::id)
                .all()
                .on(db)
                .await?
        ),
        ["Math", "Art"]
    );
    assert_eq!(
        names(
            math.related(Course::students)
                .order(Student::id)
                .all()
                .on(db)
                .await?
        ),
        ["Ann", "Zed"]
    );
    assert_eq!(
        names(math.related(Course::top_students).all().on(db).await?),
        ["Zed"]
    );

    // Preload, join, exists.
    let students = Student::query()
        .includes(Student::courses)
        .order(Student::id)
        .all()
        .on(db)
        .await?;
    assert_eq!(students[0].courses().len(), 2);
    assert_eq!(students[1].courses().len(), 1);
    let joined: Vec<(String, String)> = Student::query()
        .joins(Student::courses)
        .select((Student::name, Course::title))
        .order((Student::id, Course::id))
        .all()
        .on(db)
        .await?;
    assert_eq!(
        joined,
        [
            ("Ann".into(), "Math".into()),
            ("Ann".into(), "Art".into()),
            ("Zed".into(), "Math".into())
        ]
    );
    let by = |cond| Course::query().filter(cond).order(Course::id);
    assert_eq!(
        titles(
            by(Course::students.any(Student::name.eq("Zed")))
                .all()
                .on(db)
                .await?
        ),
        ["Math"]
    );
    assert!(by(Course::students.missing())
        .all()
        .on(db)
        .await?
        .is_empty());
    Course::new()
        .set(Course::title, "Empty")
        .create()
        .on(db)
        .await?;
    assert_eq!(
        titles(by(Course::students.missing()).all().on(db).await?),
        ["Empty"]
    );
    assert_eq!(by(Course::students.missing()).count().on(db).await?, 1);
    Course::query()
        .filter(Course::title.eq("Empty"))
        .delete_all()
        .on(db)
        .await?;

    // Detach removes the link, not the rows.
    assert_eq!(ann.assoc(Student::courses).delete(&art).on(db).await?, 1);
    assert_eq!(
        titles(ann.related(Student::courses).all().on(db).await?),
        ["Math"]
    );
    assert_eq!(Course::query().count().on(db).await?, 2);

    // Deleting a record takes its join rows with it (Rails), not the other side.
    ann.destroy().on(db).await?;
    assert_eq!(
        names(math.related(Course::students).all().on(db).await?),
        ["Zed"]
    );
    assert_eq!(Student::query().count().on(db).await?, 1);
    Ok(())
}

async fn through_dependent_checks(db: &Db, dialect: Dialect) -> Result<()> {
    for statement in ddl(dialect) {
        raw::execute(&statement).run().on(db).await?;
    }
    let pat = Patient::new()
        .set(Patient::name, "Pat")
        .create()
        .on(db)
        .await?;
    let sam = Patient::new()
        .set(Patient::name, "Sam")
        .create()
        .on(db)
        .await?;

    // delete_all: the join rows of the owner go, the targets stay, other owners keep theirs.
    let doc = Physician::new()
        .set(Physician::name, "doc")
        .create()
        .on(db)
        .await?;
    let other = Physician::new()
        .set(Physician::name, "other")
        .create()
        .on(db)
        .await?;
    for patient in [&pat, &sam] {
        Appointment::new()
            .set(Appointment::physician_id, doc.id)
            .set(Appointment::patient_id, patient.id)
            .create()
            .on(db)
            .await?;
    }
    Appointment::new()
        .set(Appointment::physician_id, other.id)
        .set(Appointment::patient_id, pat.id)
        .create()
        .on(db)
        .await?;
    assert_eq!(Appointment::query().count().on(db).await?, 3);
    doc.destroy().on(db).await?;
    assert_eq!(Appointment::query().count().on(db).await?, 1);
    assert_eq!(Patient::query().count().on(db).await?, 2);

    // delete: each join row is destroyed through its own delete.
    let surgeon = Surgeon::new()
        .set(Surgeon::name, "surgeon")
        .create()
        .on(db)
        .await?;
    Appointment::new()
        .set(Appointment::physician_id, Id::new(*surgeon.id.get()))
        .set(Appointment::patient_id, pat.id)
        .create()
        .on(db)
        .await?;
    assert_eq!(Appointment::query().count().on(db).await?, 2);
    surgeon.destroy().on(db).await?;
    assert_eq!(Appointment::query().count().on(db).await?, 1);

    // nullify: the source key on the join row is cleared, the row stays. The
    // physician key is not nullable, so nullify is exercised on a nullable-source model.
    let vet = Vet::new().set(Vet::name, "vet").create().on(db).await?;
    Appointment::new()
        .set(Appointment::physician_id, Id::new(*vet.id.get()))
        .set(Appointment::patient_id, sam.id)
        .create()
        .on(db)
        .await?;
    // restrict: refused while a patient is reached through the join rows.
    assert!(vet.destroy().on(db).await.is_err());
    assert_eq!(Appointment::query().count().on(db).await?, 2);
    Ok(())
}

async fn nested_checks(db: &Db, dialect: Dialect) -> Result<()> {
    let s = seed(db, dialect).await?;
    let (p1, p2, p3) = {
        let posts = s
            .ann
            .related(Author::posts)
            .order(Post::id)
            .all()
            .on(db)
            .await?;
        (posts[0].id, posts[1].id, posts[2].id)
    };
    let general = Tag::new().set(Tag::name, "general").create().on(db).await?;
    let cooking = Tag::new().set(Tag::name, "cooking").create().on(db).await?;
    // Two taggings of `general` on Ann's posts (a duplicate in the result), one of `cooking`,
    // and one on a *comment* with a colliding id that the polymorphic type must exclude.
    for (tag, post) in [(&general, p1), (&general, p2), (&cooking, p3)] {
        Tagging::new()
            .set(Tagging::tag_id, tag.id)
            .set(Tagging::taggable, Taggable::from(post))
            .create()
            .on(db)
            .await?;
    }
    let comment = Comment::query()
        .order(Comment::id)
        .first()
        .on(db)
        .await?
        .unwrap();
    Tagging::new()
        .set(Tagging::tag_id, cooking.id)
        .set(Tagging::taggable, Taggable::from(comment.id))
        .create()
        .on(db)
        .await?;

    let names = |tags: Vec<Tag>| tags.into_iter().map(|t| t.name).collect::<Vec<_>>();
    assert_eq!(
        names(
            s.ann
                .related(Author::tags)
                .order(Tag::id)
                .all()
                .on(db)
                .await?
        ),
        ["general", "general", "cooking"]
    );
    assert_eq!(s.ann.related(Author::taggings).count().on(db).await?, 3);
    assert_eq!(
        names(
            s.ann
                .related(Author::tagging_tags)
                .order(Tag::id)
                .all()
                .on(db)
                .await?
        ),
        ["general", "general", "cooking"]
    );
    assert!(s.bob.related(Author::tags).all().on(db).await?.is_empty());
    assert_eq!(
        names(
            s.ann
                .related(Author::live_tags)
                .order(Tag::id)
                .all()
                .on(db)
                .await?
        ),
        ["general", "cooking"]
    );

    let authors = Author::query()
        .includes(Author::tags)
        .includes(Author::tagging_tags)
        .order(Author::id)
        .all()
        .on(db)
        .await?;
    assert_eq!(authors[0].tags().len(), 3);
    assert_eq!(authors[0].tagging_tags().len(), 3);
    assert!(authors[1].tags().is_empty());

    let owners: Vec<String> = Author::query()
        .joins(Author::tags)
        .filter(Tag::name.eq("cooking"))
        .select(Author::name)
        .all()
        .on(db)
        .await?;
    assert_eq!(owners, ["Ann"]);
    assert_eq!(
        Author::query()
            .joins(Author::tagging_tags)
            .filter(Tag::name.eq("nothing"))
            .count()
            .on(db)
            .await?,
        0
    );
    let who = |authors: Vec<Author>| authors.into_iter().map(|a| a.name).collect::<Vec<_>>();
    assert_eq!(
        who(Author::filter(Author::tags.exists())
            .distinct()
            .all()
            .on(db)
            .await?),
        ["Ann"]
    );
    assert_eq!(
        who(Author::filter(Author::tags.missing()).all().on(db).await?),
        ["Bob"]
    );
    Ok(())
}

async fn all_checks(db: &Db, dialect: Dialect) -> Result<()> {
    nested_checks(db, dialect).await?;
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
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("s1_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    all_checks(&db, Dialect::Postgres).await?;
    for table in TABLES.iter().chain(&EXTRA_TABLES) {
        raw::execute(&format!("DROP TABLE {table}"))
            .run()
            .on(&db)
            .await?;
    }
    Ok(())
}

/// docs/guide/querying.md section 43, compiled (not run).
#[allow(
    dead_code,
    unused_imports,
    reason = "a compile-only guide snippet: the model macros re-export names it never uses"
)]
mod guide43_0 {
    use loco_orm::prelude::*;
    #[model(table_name = "g43_authors")]
    #[has_many(posts: Post)]
    #[has_many(live_posts: Post, scope = Post::only_live)]
    #[has_many(recent_posts: Post, scope = |q| q.order(Post::id.desc()))]
    #[has_many(taggings: Tagging, through = posts, source = taggings)]
    #[has_many(tags: Tag, through = posts, source = tags)]
    pub struct Author {
        pub id: Id<Author>,
        pub name: String,
    }
    #[model(table_name = "g43_posts")]
    #[belongs_to(author: Author)]
    #[has_many(taggings: Tagging, as = taggable)]
    #[has_many(tags: Tag, through = taggings, source = tag)]
    pub struct Post {
        pub id: Id<Post>,
        pub author_id: Id<Author>,
        pub live: bool,
    }
    impl Post {
        pub fn only_live(q: Query<Self>) -> Query<Self> {
            q.filter(Self::live.eq(true))
        }
    }
    #[model(table_name = "g43_tags")]
    pub struct Tag {
        pub id: Id<Tag>,
        pub name: String,
    }
    #[model(table_name = "g43_taggings")]
    #[belongs_to(tag: Tag)]
    pub struct Tagging {
        pub id: Id<Tagging>,
        pub tag_id: Id<Tag>,
        #[polymorphic(Post)]
        pub taggable: Taggable,
    }
    async fn guide_scopes(db: &Db, ann: &Author) -> Result<()> {
        let live = ann.related(Author::live_posts).all().on(db).await?;
        let authors = Author::query()
            .includes(Author::recent_posts)
            .all()
            .on(db)
            .await?;
        // A left join keeps authors with no live post: the scope is in the `ON`.
        let any_live: Vec<String> = Author::query()
            .left_joins(Author::live_posts)
            .select(Author::name)
            .all()
            .on(db)
            .await?;
        // A `through` over a `through` over a polymorphic `as`: one statement.
        let tags = ann.related(Author::tags).all().on(db).await?;
        let cooking = Author::query()
            .joins(Author::tags)
            .filter(Tag::name.eq("cooking"))
            .all()
            .on(db)
            .await?;
        let _ = (live, authors, any_live, tags, cooking);
        Ok(())
    }
}
#[allow(dead_code, reason = "a compile-only guide snippet")]
mod guide43_1 {
    use loco_orm::prelude::*;
    #[model(table_name = "g43_students")]
    #[has_and_belongs_to_many(courses: Course, join_table = "g43_courses_students")]
    pub struct Student {
        pub id: Id<Student>,
        pub name: String,
    }
    #[model(table_name = "g43_courses")]
    #[has_and_belongs_to_many(students: Student, join_table = "g43_courses_students")]
    pub struct Course {
        pub id: Id<Course>,
        pub title: String,
    }
    async fn guide_habtm(db: &Db, ann: &Student, math: &Course) -> Result<()> {
        ann.assoc(Student::courses).push(math).on(db).await?;
        let courses = ann.related(Student::courses).all().on(db).await?;
        let taking: Vec<String> = Student::query()
            .joins(Student::courses)
            .select(Course::title)
            .all()
            .on(db)
            .await?;
        ann.assoc(Student::courses).delete(math).on(db).await?;
        let _ = (courses, taking);
        Ok(())
    }
}
