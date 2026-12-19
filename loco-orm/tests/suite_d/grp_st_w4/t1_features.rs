//! Features of unit T1 (D99): `has_one … through` with `source_type`. SQL snapshots for
//! SQLite and Postgres; the behaviour runs against SQLite always and Postgres when
//! `ORM_PG_URL` is set.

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

#[model(table_name = "t1_members")]
#[has_one(sponsor: Sponsor, as = sponsorable)]
#[has_one(sponsor_club: Club, through = sponsor)]
pub struct Member {
    pub id: Id<Member>,
    pub name: String,
}

#[model(table_name = "t1_banners")]
pub struct Banner {
    pub id: Id<Banner>,
    pub label: String,
}

#[model(table_name = "t1_clubs")]
#[has_one(sponsor: Sponsor)]
#[has_one(sponsored_member: Member, through = sponsor, source = sponsorable, source_type = Member)]
#[has_one(sponsored_banner: Banner, through = sponsor, source = sponsorable, source_type = Banner)]
pub struct Club {
    pub id: Id<Club>,
    pub name: String,
}

#[model(table_name = "t1_sponsors")]
#[belongs_to(sponsor_club: Club, foreign_key = club_id)]
pub struct Sponsor {
    pub id: Id<Sponsor>,
    pub club_id: Id<Club>,
    #[polymorphic(Member, Banner)]
    pub sponsorable: Sponsorable,
}

const TABLES: [&str; 4] = ["t1_sponsors", "t1_clubs", "t1_banners", "t1_members"];

fn ddl(dialect: Dialect) -> Vec<String> {
    let (pk, int, text) = match dialect {
        Dialect::Sqlite => ("INTEGER PRIMARY KEY AUTOINCREMENT", "INTEGER", "TEXT"),
        _ => ("bigserial PRIMARY KEY", "bigint", "text"),
    };
    let mut out: Vec<String> = TABLES
        .iter()
        .map(|table| format!("DROP TABLE IF EXISTS {table}"))
        .collect();
    out.extend([
        format!("CREATE TABLE t1_members (id {pk}, name {text} NOT NULL)"),
        format!("CREATE TABLE t1_banners (id {pk}, label {text} NOT NULL)"),
        format!("CREATE TABLE t1_clubs (id {pk}, name {text} NOT NULL)"),
        format!("CREATE TABLE t1_sponsors (id {pk}, club_id {int} NOT NULL REFERENCES t1_clubs(id), sponsorable_type {text} NOT NULL, sponsorable_id {int} NOT NULL)"),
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
    snap(
        "has_one through source_type join",
        |d| Club::query().joins(Club::sponsored_member).select(Member::name).to_sql(d),
        "SELECT \"t1_members\".\"name\" FROM \"t1_clubs\" INNER JOIN \"t1_sponsors\" ON \"t1_sponsors\".\"sponsorable_type\" = ? AND \"t1_sponsors\".\"club_id\" = \"t1_clubs\".\"id\" INNER JOIN \"t1_members\" ON \"t1_members\".\"id\" = \"t1_sponsors\".\"sponsorable_id\"",
        "SELECT \"t1_members\".\"name\" FROM \"t1_clubs\" INNER JOIN \"t1_sponsors\" ON \"t1_sponsors\".\"sponsorable_type\" = $1 AND \"t1_sponsors\".\"club_id\" = \"t1_clubs\".\"id\" INNER JOIN \"t1_members\" ON \"t1_members\".\"id\" = \"t1_sponsors\".\"sponsorable_id\"",
    );
    snap(
        "has_one through source_type left join",
        |d| Club::query().left_joins(Club::sponsored_banner).select(Club::name).to_sql(d),
        "SELECT \"t1_clubs\".\"name\" FROM \"t1_clubs\" LEFT OUTER JOIN \"t1_sponsors\" ON \"t1_sponsors\".\"sponsorable_type\" = ? AND \"t1_sponsors\".\"club_id\" = \"t1_clubs\".\"id\" LEFT OUTER JOIN \"t1_banners\" ON \"t1_banners\".\"id\" = \"t1_sponsors\".\"sponsorable_id\"",
        "SELECT \"t1_clubs\".\"name\" FROM \"t1_clubs\" LEFT OUTER JOIN \"t1_sponsors\" ON \"t1_sponsors\".\"sponsorable_type\" = $1 AND \"t1_sponsors\".\"club_id\" = \"t1_clubs\".\"id\" LEFT OUTER JOIN \"t1_banners\" ON \"t1_banners\".\"id\" = \"t1_sponsors\".\"sponsorable_id\"",
    );
    snap(
        "has_one through source_type exists",
        |d| Club::filter(Club::sponsored_member.exists()).to_sql(d),
        "SELECT \"t1_clubs\".\"id\", \"t1_clubs\".\"name\" FROM \"t1_clubs\" INNER JOIN \"t1_sponsors\" ON \"t1_sponsors\".\"sponsorable_type\" = ? AND \"t1_sponsors\".\"club_id\" = \"t1_clubs\".\"id\" INNER JOIN \"t1_members\" ON \"t1_members\".\"id\" = \"t1_sponsors\".\"sponsorable_id\" WHERE \"t1_members\".\"id\" IS NOT NULL",
        "SELECT \"t1_clubs\".\"id\", \"t1_clubs\".\"name\" FROM \"t1_clubs\" INNER JOIN \"t1_sponsors\" ON \"t1_sponsors\".\"sponsorable_type\" = $1 AND \"t1_sponsors\".\"club_id\" = \"t1_clubs\".\"id\" INNER JOIN \"t1_members\" ON \"t1_members\".\"id\" = \"t1_sponsors\".\"sponsorable_id\" WHERE \"t1_members\".\"id\" IS NOT NULL",
    );
}

struct Seed {
    moustache: Club,
    skull: Club,
    groucho: Member,
}

async fn seed(db: &Db, dialect: Dialect) -> Result<Seed> {
    for statement in ddl(dialect) {
        raw::execute(&statement).run().on(db).await?;
    }
    let groucho = Member::new()
        .set(Member::name, "Groucho")
        .create()
        .on(db)
        .await?;
    let banner = Banner::new()
        .set(Banner::label, "b1")
        .create()
        .on(db)
        .await?;
    let moustache = Club::new()
        .set(Club::name, "Moustache")
        .create()
        .on(db)
        .await?;
    let skull = Club::new().set(Club::name, "Skull").create().on(db).await?;
    Club::new()
        .set(Club::name, "Lonely")
        .create()
        .on(db)
        .await?;
    Sponsor::new()
        .set(Sponsor::club_id, moustache.id)
        .set(Sponsor::sponsorable, groucho.id)
        .create()
        .on(db)
        .await?;
    Sponsor::new()
        .set(Sponsor::club_id, skull.id)
        .set(Sponsor::sponsorable, banner.id)
        .create()
        .on(db)
        .await?;
    Ok(Seed {
        moustache,
        skull,
        groucho,
    })
}

async fn every_check(db: &Db, dialect: Dialect) -> Result<()> {
    let s = seed(db, dialect).await?;

    // The one row `source_type` reaches; the other target type is not read as a member.
    let member = s
        .moustache
        .related(Club::sponsored_member)
        .first()
        .on(db)
        .await?;
    assert_eq!(member.map(|m| m.name), Some("Groucho".to_owned()));
    assert!(s
        .skull
        .related(Club::sponsored_member)
        .first()
        .on(db)
        .await?
        .is_none());
    let banner = s
        .skull
        .related(Club::sponsored_banner)
        .first()
        .on(db)
        .await?;
    assert_eq!(banner.map(|b| b.label), Some("b1".to_owned()));
    assert!(s
        .moustache
        .related(Club::sponsored_banner)
        .first()
        .on(db)
        .await?
        .is_none());

    // The other side: a member reaches its club through the sponsor `as`.
    let club = s
        .groucho
        .related(Member::sponsor_club)
        .first()
        .on(db)
        .await?;
    assert_eq!(club.map(|c| c.name), Some("Moustache".to_owned()));

    // Scope: `exists`, `missing`.
    let by = |cond| Club::query().filter(cond).order(Club::id);
    let names = |clubs: Vec<Club>| clubs.into_iter().map(|c| c.name).collect::<Vec<_>>();
    assert_eq!(
        names(by(Club::sponsored_member.exists()).all().on(db).await?),
        ["Moustache"]
    );
    assert_eq!(
        names(by(Club::sponsored_banner.exists()).all().on(db).await?),
        ["Skull"]
    );
    assert_eq!(
        names(by(Club::sponsored_member.missing()).all().on(db).await?),
        ["Skull", "Lonely"]
    );

    // Join.
    let joined: Vec<String> = Club::query()
        .joins(Club::sponsored_member)
        .select(Member::name)
        .all()
        .on(db)
        .await?;
    assert_eq!(joined, ["Groucho"]);

    // Preload: one statement per relation, a missing target is `None`.
    let clubs = Club::query()
        .includes(Club::sponsored_member)
        .includes(Club::sponsored_banner)
        .order(Club::id)
        .all()
        .on(db)
        .await?;
    assert_eq!(
        clubs[0].sponsored_member().map(|m| m.name.as_str()),
        Some("Groucho")
    );
    assert!(clubs[0].sponsored_banner().is_none());
    assert!(clubs[1].sponsored_member().is_none());
    assert_eq!(
        clubs[1].sponsored_banner().map(|b| b.label.as_str()),
        Some("b1")
    );
    assert!(clubs[2].sponsored_member().is_none());
    Ok(())
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    every_check(&db, Dialect::Sqlite).await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("t1_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    every_check(&db, Dialect::Postgres).await?;
    for table in TABLES {
        raw::execute(&format!("DROP TABLE {table}"))
            .run()
            .on(&db)
            .await?;
    }
    Ok(())
}
