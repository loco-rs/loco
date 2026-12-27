//! `has_and_belongs_to_many` writers: `dev.assoc(Dev::projects).push / create /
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
use loco_orm::{DeprecatedAssociations, DeprecationMode, UseContext};

#[model(table_name = "c2f_devs")]
#[has_and_belongs_to_many(projects: Project, join_table = "c2f_devs_projects")]
#[has_and_belongs_to_many(old_projects: Project, join_table = "c2f_devs_projects", deprecated)]
#[has_and_belongs_to_many(
    p1_projects: Project,
    join_table = "c2f_devs_projects",
    scope = |q| q.filter(Project::name.eq("p1"))
)]
pub struct Dev {
    pub id: Id<Dev>,
    pub name: String,
}

#[model(table_name = "c2f_projects")]
#[has_and_belongs_to_many(devs: Dev, join_table = "c2f_devs_projects")]
pub struct Project {
    pub id: Id<Project>,
    pub name: String,
}

#[model(table_name = "c2f_clubs")]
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

#[model(table_name = "c2f_members")]
pub struct Member {
    pub id: Id<Member>,
    pub name: String,
}

#[model(table_name = "c2f_memberships")]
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

#[model(table_name = "c2f_topics")]
#[has_many(replies: Reply, foreign_key = topic_id)]
pub struct Topic {
    pub id: Id<Topic>,
    #[column(default)]
    pub replies_count: i32,
}

#[model(table_name = "c2f_replies")]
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
        .filter(|s| {
            !s.starts_with("BEGIN") && !s.starts_with("COMMIT") && !s.starts_with("ROLLBACK")
        })
        .collect()
}

async fn every_check(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    let seen = Seen::on(db);
    let ann = Dev::new().set(Dev::name, "Ann").create().on(db).await?;
    let bob = Dev::new().set(Dev::name, "Bob").create().on(db).await?;
    let (p1, p2, p3) = (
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
        Project::new()
            .set(Project::name, "p3")
            .create()
            .on(db)
            .await?,
    );
    seen.take();

    // `<<`: one INSERT into the join table.
    let projects = ann.assoc(Dev::projects);
    projects.push(&p1).on(db).await?;
    assert_eq!(
        seen.take(),
        ["INSERT INTO \"c2f_devs_projects\" (\"dev_id\", \"project_id\") VALUES (?, ?)"]
    );
    // `concat(a, b)` is one statement; a second `<<` of a linked record adds a second row.
    projects.push_all(&[p2.clone(), p2.clone()]).on(db).await?;
    assert_eq!(seen.take().len(), 1);
    assert_eq!(ann.related(Dev::projects).count().on(db).await?, 3);
    assert!(projects.contains(&p2).on(db).await?);
    assert!(!projects.contains(&p3).on(db).await?);
    seen.take();
    // `delete` removes every join row of the pair and leaves the target.
    assert_eq!(projects.delete(&p2).on(db).await?, 2);
    assert_eq!(
        seen.take()[0],
        "DELETE FROM \"c2f_devs_projects\" WHERE \"c2f_devs_projects\".\"dev_id\" = ? AND \"c2f_devs_projects\".\"project_id\" IN (?)"
    );
    assert_eq!(Project::query().count().on(db).await?, 3);

    // `create`: the target, then the join row, in one transaction.
    let made = projects
        .create(Project::new().set(Project::name, "made"))
        .on(db)
        .await?;
    assert_eq!(made.name, "made");
    assert_eq!(projects.ids().on(db).await?.len(), 2);
    assert!(made.assoc(Project::devs).contains(&ann).on(db).await?);

    // `replace`: only the difference is written.
    seen.take();
    assert_eq!(projects.replace(&[p1.clone(), p3.clone()]).on(db).await?, 1);
    let statements = seen.take();
    assert_eq!(statements.len(), 3, "{statements:?}"); // read, delete, insert
    let mut names: Vec<String> = projects
        .load()
        .on(db)
        .await?
        .iter()
        .map(|p| p.name.clone())
        .collect();
    names.sort();
    assert_eq!(names, ["p1", "p3"]);

    // `ids=`: `NotFound` for a missing row, nothing written.
    let missing = Id::<Project>::new(9999);
    assert!(matches!(
        projects.set_ids([p1.id, missing]).on(db).await,
        Err(Error::NotFound { .. })
    ));
    assert_eq!(ann.related(Dev::projects).count().on(db).await?, 2);
    projects.set_ids([p2.id]).on(db).await?;
    assert_eq!(projects.ids().on(db).await?, vec![p2.id]);

    // The other owner is untouched; `clear` takes the links and keep the rows.
    bob.assoc(Dev::projects).push(&p1).on(db).await?;
    assert_eq!(projects.clear().on(db).await?, 1);
    assert!(!ann.related(Dev::projects).exists().on(db).await?);
    assert_eq!(bob.related(Dev::projects).count().on(db).await?, 1);
    assert_eq!(Project::query().count().on(db).await?, 4);
    assert_eq!(bob.assoc(Dev::projects).clear().on(db).await?, 1);
    habtm_replace_compares_the_members(db, &seen).await?;
    through_and_counters(db).await?;
    guide_example(db).await
}

/// `replace` compares with the relation's members, as Rails does: a target outside its scope is
/// no member, so it is linked again. It links a repeated target twice, and reports a deprecated
/// habtm's writers.
async fn habtm_replace_compares_the_members(db: &Db, seen: &Seen) -> Result<()> {
    let dev = Dev::new().set(Dev::name, "Scoped").create().on(db).await?;
    let a = Project::new()
        .set(Project::name, "p1")
        .create()
        .on(db)
        .await?;
    let b = Project::new()
        .set(Project::name, "other")
        .create()
        .on(db)
        .await?;
    dev.assoc(Dev::projects)
        .push_all(&[a.clone(), b.clone()])
        .on(db)
        .await?;

    // The scoped relation sees `a` only: `b` is linked again.
    let scoped = dev.assoc(Dev::p1_projects);
    assert_eq!(dev.related(Dev::p1_projects).count().on(db).await?, 1);
    seen.take();
    assert_eq!(scoped.replace(&[a.clone(), b.clone()]).on(db).await?, 1);
    let statements = seen.take();
    assert_eq!(
        statements[0],
        "SELECT \"c2f_devs_projects\".\"project_id\" FROM \"c2f_devs_projects\" WHERE \"c2f_devs_projects\".\"dev_id\" = ? AND EXISTS(SELECT 1 FROM \"c2f_projects\" WHERE \"c2f_projects\".\"name\" = ? AND \"c2f_projects\".\"id\" = \"c2f_devs_projects\".\"project_id\")"
    );
    assert_eq!(statements.len(), 2, "{statements:?}"); // nothing to delete
    assert_eq!(dev.related(Dev::projects).count().on(db).await?, 3);

    // A repeated target is linked twice (Rails `post.people = [a, a]`; a habtm is a has_many through).
    let projects = dev.assoc(Dev::projects);
    projects.clear().on(db).await?;
    assert_eq!(projects.replace(&[a.clone(), a.clone()]).on(db).await?, 2);
    assert_eq!(dev.related(Dev::projects).count().on(db).await?, 2);
    projects.clear().on(db).await?;

    // The writers of a deprecated habtm are reported.
    let uses: Arc<Mutex<Vec<loco_orm::AssociationUse>>> = Arc::default();
    let sink = Arc::clone(&uses);
    db.on_deprecated_association(move |u, _| sink.lock().unwrap().push(*u));
    db.set_deprecated_associations(DeprecatedAssociations::mode(DeprecationMode::Notify));
    let old = dev.assoc(Dev::old_projects);
    old.replace(std::slice::from_ref(&a)).on(db).await?;
    old.set_ids([a.id]).on(db).await?;
    let contexts: Vec<_> = std::mem::take(&mut *uses.lock().unwrap())
        .iter()
        .map(|u| u.context)
        .collect();
    assert!(contexts.contains(&UseContext::Method(loco_orm::MethodKind::Assign)));
    assert!(contexts.contains(&UseContext::Method(loco_orm::MethodKind::SetIds)));
    db.set_deprecated_associations(DeprecatedAssociations::default());
    dev.assoc(Dev::projects).clear().on(db).await?;
    seen.take();
    Ok(())
}

async fn through_and_counters(db: &Db) -> Result<()> {
    let seen = Seen::on(db);
    let club = Club::new().set(Club::name, "Rails").create().on(db).await?;
    let (ann, bob) = (
        Member::new()
            .set(Member::name, "Ann")
            .create()
            .on(db)
            .await?,
        Member::new()
            .set(Member::name, "Bob")
            .create()
            .on(db)
            .await?,
    );

    // A through link's scope (`favorite: true`) is written on the join row it creates.
    seen.take();
    club.assoc(Club::favorites).push(&ann).on(db).await?;
    assert_eq!(
        seen.take(),
        ["INSERT INTO \"c2f_memberships\" (\"club_id\", \"member_id\", \"favorite\") VALUES (?, ?, ?)"]
    );
    assert!(club.related(Club::favorites).exists().on(db).await?);
    // `create_with` / `push_with` write attributes of the join row explicitly.
    let made = club
        .assoc(Club::members)
        .create_with(
            Member::new().set(Member::name, "Cy"),
            Membership::new().set(Membership::note, "founder"),
        )
        .on(db)
        .await?;
    let join = club
        .related(Club::memberships)
        .order(Membership::id.desc())
        .first()
        .on(db)
        .await?
        .unwrap();
    assert_eq!(
        (join.member_id, join.note.as_deref()),
        (made.id, Some("founder"))
    );
    club.assoc(Club::members)
        .push_with(&bob, Membership::new().set(Membership::note, "guest"))
        .on(db)
        .await?;
    assert_eq!(club.related(Club::members).count().on(db).await?, 3);

    // A target listed twice is linked twice (Rails' `post.people = [a, a]`, which its own test
    // pins); `replace` adds only the missing links.
    let members = club.assoc(Club::members);
    members.clear().on(db).await?;
    assert_eq!(
        members.replace(&[ann.clone(), ann.clone()]).on(db).await?,
        2
    );
    assert_eq!(club.related(Club::members).count().on(db).await?, 2);
    assert_eq!(
        members.replace(&[ann.clone(), ann.clone()]).on(db).await?,
        0
    );
    // Listed once, it is linked once: Rails' `difference` counts occurrences, so the other link goes.
    members.replace(std::slice::from_ref(&ann)).on(db).await?;
    assert_eq!(club.related(Club::members).count().on(db).await?, 1);
    members.replace(std::slice::from_ref(&bob)).on(db).await?;
    assert_eq!(members.ids().on(db).await?, vec![bob.id]);
    members.clear().on(db).await?;
    assert!(!club.related(Club::members).exists().on(db).await?);

    // `clear` / `delete_all` keep the owner's counter cache.
    let topic = Topic::new().create().on(db).await?;
    let replies = topic.assoc(Topic::replies);
    for _ in 0..3 {
        replies.create(Reply::new()).on(db).await?;
    }
    assert_eq!(topic.reload().on(db).await?.replies_count, 3);
    assert_eq!(replies.clear().on(db).await?, 3);
    assert_eq!(topic.reload().on(db).await?.replies_count, 0);
    assert_eq!(
        Reply::query().count().on(db).await?,
        3,
        "an unmarked has_many nullifies the key"
    );
    Ok(())
}

async fn guide_example(db: &Db) -> Result<()> {
    let dev = Dev::new().set(Dev::name, "Guide").create().on(db).await?;
    let a = Project::new()
        .set(Project::name, "a")
        .create()
        .on(db)
        .await?;
    let b = Project::new()
        .set(Project::name, "b")
        .create()
        .on(db)
        .await?;
    let projects = dev.assoc(Dev::projects);
    projects.push(&a).on(db).await?; // `dev.projects << a`
    projects
        .create(Project::new().set(Project::name, "c"))
        .on(db)
        .await?; // `dev.projects.create(name: "c")`
    projects.replace(std::slice::from_ref(&b)).on(db).await?; // `dev.projects = [b]`
    assert_eq!(projects.ids().on(db).await?, vec![b.id]);
    projects.set_ids([a.id, b.id]).on(db).await?; // `dev.project_ids = [..]`
    assert_eq!(dev.related(Dev::projects).count().on(db).await?, 2);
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
        eprintln!("c2_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    every_check(&db, &POSTGRES_DDL).await?;
    for table in ["devs_projects", "projects", "devs"] {
        raw::execute(&format!("DROP TABLE c2f_{table}"))
            .run()
            .on(&db)
            .await?;
    }
    Ok(())
}
