//! `has_and_belongs_to_many` writers (unit C2, D128): `dev.assoc(Dev::projects).push / create /
//! delete / clear / replace / set_ids` and the collection reads. SQL snapshots for SQLite and
//! Postgres; behaviour on SQLite always and Postgres when `ORM_PG_URL` is set.
//! `docs/guide/querying.md` §63 is `guide_example`.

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

#[model(table = "c2f_devs")]
#[has_and_belongs_to_many(projects: Project, join_table = "c2f_devs_projects")]
pub struct Dev {
    pub id: Id<Dev>,
    pub name: String,
}

#[model(table = "c2f_projects")]
#[has_and_belongs_to_many(devs: Dev, join_table = "c2f_devs_projects")]
pub struct Project {
    pub id: Id<Project>,
    pub name: String,
}

#[model(table = "c2f_clubs")]
#[has_many(memberships: Membership, foreign_key = club_id)]
#[has_many(
    favorite_memberships: Membership,
    foreign_key = club_id,
    scope = |q| q.filter(Membership::favorite.eq(true))
)]
#[has_many(favorites: Member, through = favorite_memberships, source = member)]
#[has_many(members: Member, through = memberships, source = member)]
pub struct Club {
    pub id: Id<Club>,
    pub name: String,
}

#[model(table = "c2f_members")]
pub struct Member {
    pub id: Id<Member>,
    pub name: String,
}

#[model(table = "c2f_memberships")]
#[belongs_to(club: Club)]
#[belongs_to(member: Member)]
pub struct Membership {
    pub id: Id<Membership>,
    pub club_id: Id<Club>,
    pub member_id: Id<Member>,
    #[column(default)]
    pub favorite: bool,
    #[column(default)]
    pub note: Option<String>,
}

#[model(table = "c2f_topics")]
#[has_many(replies: Reply, foreign_key = topic_id)]
pub struct Topic {
    pub id: Id<Topic>,
    #[column(default)]
    pub replies_count: i32,
}

#[model(table = "c2f_replies")]
#[belongs_to(topic: Topic, counter_cache = replies_count)]
pub struct Reply {
    pub id: Id<Reply>,
    pub topic_id: Option<Id<Topic>>,
}

const SQLITE_DDL: [&str; 8] = [
    "CREATE TABLE c2f_clubs (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
    "CREATE TABLE c2f_members (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
    "CREATE TABLE c2f_memberships (id INTEGER PRIMARY KEY AUTOINCREMENT, club_id INTEGER NOT NULL, member_id INTEGER NOT NULL, favorite BOOLEAN NOT NULL DEFAULT 0, note TEXT)",
    "CREATE TABLE c2f_topics (id INTEGER PRIMARY KEY AUTOINCREMENT, replies_count INTEGER NOT NULL DEFAULT 0)",
    "CREATE TABLE c2f_replies (id INTEGER PRIMARY KEY AUTOINCREMENT, topic_id INTEGER)",
    "CREATE TABLE c2f_devs (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
    "CREATE TABLE c2f_projects (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
    "CREATE TABLE c2f_devs_projects (dev_id INTEGER NOT NULL, project_id INTEGER NOT NULL)",
];

const POSTGRES_DDL: [&str; 16] = [
    "DROP TABLE IF EXISTS c2f_replies",
    "DROP TABLE IF EXISTS c2f_topics",
    "DROP TABLE IF EXISTS c2f_memberships",
    "DROP TABLE IF EXISTS c2f_members",
    "DROP TABLE IF EXISTS c2f_clubs",
    "CREATE TABLE c2f_clubs (id bigserial PRIMARY KEY, name text NOT NULL)",
    "CREATE TABLE c2f_members (id bigserial PRIMARY KEY, name text NOT NULL)",
    "CREATE TABLE c2f_memberships (id bigserial PRIMARY KEY, club_id bigint NOT NULL, member_id bigint NOT NULL, favorite boolean NOT NULL DEFAULT false, note text)",
    "CREATE TABLE c2f_topics (id bigserial PRIMARY KEY, replies_count integer NOT NULL DEFAULT 0)",
    "CREATE TABLE c2f_replies (id bigserial PRIMARY KEY, topic_id bigint)",
    "DROP TABLE IF EXISTS c2f_devs_projects",
    "DROP TABLE IF EXISTS c2f_projects",
    "DROP TABLE IF EXISTS c2f_devs",
    "CREATE TABLE c2f_devs (id bigserial PRIMARY KEY, name text NOT NULL)",
    "CREATE TABLE c2f_projects (id bigserial PRIMARY KEY, name text NOT NULL)",
    "CREATE TABLE c2f_devs_projects (dev_id bigint NOT NULL, project_id bigint NOT NULL)",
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
        plain(std::mem::take(&mut *self.0.lock().unwrap()))
    }
}

/// Placeholders folded to `?`, transaction control left out.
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
        .filter(|s| !s.starts_with("BEGIN") && !s.starts_with("COMMIT") && !s.starts_with("ROLLBACK"))
        .collect()
}

async fn every_check(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run(db).await?;
    }
    let seen = Seen::on(db);
    let ann = Dev::new().name("Ann").create(db).await?;
    let bob = Dev::new().name("Bob").create(db).await?;
    let (p1, p2, p3) = (
        Project::new().name("p1").create(db).await?,
        Project::new().name("p2").create(db).await?,
        Project::new().name("p3").create(db).await?,
    );
    seen.take();

    // `<<`: one INSERT into the join table.
    let projects = ann.assoc(Dev::projects);
    projects.push(db, &p1).await?;
    assert_eq!(
        seen.take(),
        ["INSERT INTO \"c2f_devs_projects\" (\"dev_id\", \"project_id\") VALUES (?, ?)"]
    );
    // `concat(a, b)` is one statement; a second `<<` of a linked record adds a second row.
    projects.push_all(db, &[p2.clone(), p2.clone()]).await?;
    assert_eq!(seen.take().len(), 1);
    assert_eq!(projects.count(db).await?, 3);
    assert!(projects.contains(db, &p2).await?);
    assert!(!projects.contains(db, &p3).await?);
    seen.take();
    // `delete` removes every join row of the pair and leaves the target.
    assert_eq!(projects.delete(db, &p2).await?, 2);
    assert_eq!(
        seen.take()[0],
        "DELETE FROM \"c2f_devs_projects\" WHERE \"c2f_devs_projects\".\"dev_id\" = ? AND \"c2f_devs_projects\".\"project_id\" IN (?)"
    );
    assert_eq!(Project::query().count(db).await?, 3);

    // `create`: the target, then the join row, in one transaction.
    let made = projects.create(db, Project::new().name("made")).await?;
    assert_eq!(made.name, "made");
    assert_eq!(projects.ids(db).await?.len(), 2);
    assert!(made.assoc(Project::devs).contains(db, &ann).await?);

    // `replace`: only the difference is written.
    seen.take();
    assert_eq!(projects.replace(db, &[p1.clone(), p3.clone()]).await?, 1);
    let statements = seen.take();
    assert_eq!(statements.len(), 3, "{statements:?}"); // read, delete, insert
    let mut names: Vec<String> = projects.load(db).await?.iter().map(|p| p.name.clone()).collect();
    names.sort();
    assert_eq!(names, ["p1", "p3"]);

    // `ids=`: `NotFound` for a missing row, nothing written.
    let missing = Id::<Project>::new(9999);
    assert!(projects.set_ids(db, [p1.id, missing]).await.is_err());
    assert_eq!(projects.count(db).await?, 2);
    projects.set_ids(db, [p2.id]).await?;
    assert_eq!(projects.ids(db).await?, vec![p2.id]);

    // The other owner is untouched; `clear` / `destroy_all` take the links and keep the rows.
    bob.assoc(Dev::projects).push(db, &p1).await?;
    assert_eq!(projects.clear(db).await?, 1);
    assert!(projects.is_empty(db).await?);
    assert_eq!(bob.assoc(Dev::projects).count(db).await?, 1);
    assert_eq!(Project::query().count(db).await?, 4);
    assert_eq!(bob.assoc(Dev::projects).destroy_all(db).await?, 1);
    through_and_counters(db).await?;
    guide_example(db).await
}

async fn through_and_counters(db: &Db) -> Result<()> {
    let seen = Seen::on(db);
    let club = Club::new().name("Rails").create(db).await?;
    let (ann, bob) = (
        Member::new().name("Ann").create(db).await?,
        Member::new().name("Bob").create(db).await?,
    );

    // A through link's scope (`favorite: true`) is written on the join row it creates.
    seen.take();
    club.assoc(Club::favorites).push(db, &ann).await?;
    assert_eq!(
        seen.take(),
        ["INSERT INTO \"c2f_memberships\" (\"club_id\", \"member_id\", \"favorite\") VALUES (?, ?, ?)"]
    );
    assert!(club.related(Club::favorites).exists(db).await?);
    // `create_with` / `push_with` write attributes of the join row explicitly.
    let made = club
        .assoc(Club::members)
        .create_with(db, Member::new().name("Cy"), Membership::new().note("founder"))
        .await?;
    let join = club.related(Club::memberships).order_by(Membership::id.desc()).first(db).await?.unwrap();
    assert_eq!((join.member_id, join.note.as_deref()), (made.id, Some("founder")));
    club.assoc(Club::members).push_with(db, &bob, Membership::new().note("guest")).await?;
    assert_eq!(club.related(Club::members).count(db).await?, 3);

    // A target listed twice is linked twice; `replace` adds only the missing links.
    let members = club.assoc(Club::members);
    members.clear(db).await?;
    members.replace(db, &[ann.clone()]).await?;
    members.replace(db, &[ann.clone(), ann.clone()]).await?;
    assert_eq!(members.count(db).await?, 2);
    members.replace(db, &[bob.clone()]).await?;
    assert_eq!(members.ids(db).await?, vec![bob.id]);
    members.destroy_all(db).await?;
    assert!(members.is_empty(db).await?);

    // `clear` / `delete_all` keep the owner's counter cache.
    let topic = Topic::new().create(db).await?;
    let replies = topic.assoc(Topic::replies);
    for _ in 0..3 {
        replies.create(db, Reply::new()).await?;
    }
    assert_eq!(topic.reload(db).await?.replies_count, 3);
    assert_eq!(replies.clear(db).await?, 3);
    assert_eq!(topic.reload(db).await?.replies_count, 0);
    assert_eq!(Reply::query().count(db).await?, 3, "an unmarked has_many nullifies the key");
    Ok(())
}

async fn guide_example(db: &Db) -> Result<()> {
    let dev = Dev::new().name("Guide").create(db).await?;
    let a = Project::new().name("a").create(db).await?;
    let b = Project::new().name("b").create(db).await?;
    let projects = dev.assoc(Dev::projects);
    projects.push(db, &a).await?; // `dev.projects << a`
    projects.create(db, Project::new().name("c")).await?; // `dev.projects.create(name: "c")`
    projects.replace(db, &[b.clone()]).await?; // `dev.projects = [b]`
    assert_eq!(projects.ids(db).await?, vec![b.id]);
    projects.set_ids(db, [a.id, b.id]).await?; // `dev.project_ids = [..]`
    assert_eq!(projects.count(db).await?, 2);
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
        eprintln!("c2_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    every_check(&db, &POSTGRES_DDL).await?;
    for table in ["devs_projects", "projects", "devs"] {
        raw::execute(&format!("DROP TABLE c2f_{table}")).run(&db).await?;
    }
    Ok(())
}
