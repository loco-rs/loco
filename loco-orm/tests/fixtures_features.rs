//! The fixtures loader (D802): YAML per table, label references, `DEFAULTS`, `$LABEL`, ids from
//! labels, typed values, the accessor by label and rollback with the transaction. SQLite
//! always, PostgreSQL when `ORM_PG_URL` is set.

#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines
)]

use loco_orm::fixtures::{identify, Fixtures};
use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::Dialect;

#[model(table = "fx_authors")]
#[has_many(posts: Post)]
pub struct Author {
    pub id: Id<Author>,
    pub name: String,
    pub active: bool,
    pub born: Option<Date>,
    pub score: f64,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model(table = "fx_tags")]
pub struct Tag {
    pub id: Id<Tag>,
    pub name: String,
}

#[model(table = "fx_posts")]
#[belongs_to(author: Author)]
#[has_and_belongs_to_many(tags: Tag, join_table = "fx_posts_tags")]
pub struct Post {
    pub id: Id<Post>,
    pub author_id: Id<Author>,
    pub title: String,
    pub meta: Json<serde_json::Value>,
}

const AUTHORS: &str = "
DEFAULTS:
  active: true
  score: 1.5
david:
  name: David $LABEL
  born: 1979-10-15
mary:
  name: Mary
  active: false
  created_at: 2020-01-02 03:04:05
";

const TAGS: &str = "
rust:
  name: Rust
orm:
  name: ORM
";

const POSTS: &str = "
welcome:
  title: Welcome
  author: david
  meta: {tags: [a, b], n: 2}
  tags: [rust, orm]
second:
  title: Second
  author: mary
  meta: {}
  tags: [orm]
";

fn fixtures() -> Fixtures {
    Fixtures::new()
        .table::<Author>(AUTHORS)
        .unwrap()
        .table::<Tag>(TAGS)
        .unwrap()
        .table::<Post>(POSTS)
        .unwrap()
        .refer(Post::author)
        .habtm(Post::tags)
}

async fn schema(db: &Db, dialect: Dialect) -> Result<()> {
    let (pk, int, text, ts, boolean, date, double, json) = match dialect {
        Dialect::Sqlite => (
            "INTEGER PRIMARY KEY",
            "INTEGER",
            "TEXT",
            "TIMESTAMP",
            "BOOLEAN",
            "DATE",
            "REAL",
            "TEXT",
        ),
        _ => (
            "bigint PRIMARY KEY",
            "bigint",
            "text",
            "timestamptz",
            "boolean",
            "date",
            "double precision",
            "jsonb",
        ),
    };
    for table in ["fx_posts_tags", "fx_posts", "fx_tags", "fx_authors"] {
        raw::execute(&format!("DROP TABLE IF EXISTS {table}"))
            .run(db)
            .await?;
    }
    raw::execute(&format!(
        "CREATE TABLE fx_authors (id {pk}, name {text} NOT NULL, active {boolean} NOT NULL, born {date}, score {double} NOT NULL, created_at {ts} NOT NULL, updated_at {ts} NOT NULL)"
    ))
    .run(db)
    .await?;
    raw::execute(&format!(
        "CREATE TABLE fx_posts (id {pk}, author_id {int} NOT NULL REFERENCES fx_authors(id), title {text} NOT NULL, meta {json} NOT NULL)"
    ))
    .run(db)
    .await?;
    raw::execute(&format!(
        "CREATE TABLE fx_tags (id {pk}, name {text} NOT NULL)"
    ))
    .run(db)
    .await?;
    raw::execute(&format!(
        "CREATE TABLE fx_posts_tags (post_id {int} NOT NULL, tag_id {int} NOT NULL)"
    ))
    .run(db)
    .await?;
    Ok(())
}

async fn every_check(db: &Db, dialect: Dialect) -> Result<()> {
    schema(db, dialect).await?;
    let fx = fixtures();

    // Rails' own ids: `ActiveRecord::FixtureSet.identify`.
    assert_eq!(identify("ruby"), 207_281_424);
    assert_eq!(identify("sapphire_2"), 1_066_363_776);

    {
        // Loaded in a transaction, then rolled back by dropping it: the next test starts clean.
        let tx = db.begin().await?;
        assert_eq!(fx.load(&tx).await?, 9);
        let david: Author = fx.get("david", &tx).await?;
        assert_eq!(david.id.into_inner(), identify("david"));
        assert_eq!(david.name, "David david", "$LABEL is the row's label");
        assert!(david.active, "DEFAULTS fills what the row leaves out");
        assert!((david.score - 1.5).abs() < f64::EPSILON);
        assert_eq!(david.born.unwrap().to_string(), "1979-10-15");
        let mary: Author = fx.get("mary", &tx).await?;
        assert!(!mary.active, "a row overrides DEFAULTS");
        assert_eq!(mary.created_at.to_rfc3339(), "2020-01-02T03:04:05+00:00");
        assert_ne!(
            david.created_at, mary.created_at,
            "created_at is the load's clock unless given"
        );

        // A label reference writes the foreign key; the association walks it.
        let welcome: Post = fx.get("welcome", &tx).await?;
        assert_eq!(welcome.author_id.into_inner(), identify("david"));
        assert_eq!(welcome.meta.0["tags"][1], "b");
        let author = welcome.related(Post::author).first(&tx).await?.unwrap();
        assert_eq!(author.name, "David david");
        let tags = welcome
            .related(Post::tags)
            .order_by(Tag::name)
            .all(&tx)
            .await?;
        assert_eq!(
            tags.iter().map(|t| t.name.as_str()).collect::<Vec<_>>(),
            ["ORM", "Rust"],
            "inline habtm labels wrote the join rows"
        );
        let second: Post = fx.get("second", &tx).await?;
        assert_eq!(second.related(Post::tags).all(&tx).await?.len(), 1);
        assert_eq!(Author::query().all(&tx).await?.len(), 2);
        assert_eq!(fx.labels::<Post>(), ["welcome", "second"]);
    }
    assert_eq!(
        Author::query().all(db).await?.len(),
        0,
        "dropping the transaction rolled the fixtures back"
    );

    // An unknown label is an error naming it; so are a key that is no column and a bad value.
    let tx = db.begin().await?;
    fx.load(&tx).await?;
    let e = fx.get::<Author, _>("nobody", &tx).await.unwrap_err();
    assert!(e.to_string().contains("nobody"), "{e}");
    drop(tx);
    let bad = |yaml: &str| Fixtures::new().table::<Author>(yaml).unwrap();
    for (yaml, needle) in [
        ("x:\n  nope: 1", "`nope` is not a column"),
        ("x:\n  name: n\n  active: maybe\n  score: 1\n", "active"),
        ("x:\n  name: <%= 1 %>\n  active: true\n  score: 1\n", "ERB"),
        ("x:\n  name: ~\n  active: true\n  score: 1\n", "NOT NULL"),
    ] {
        let tx = db.begin().await?;
        let e = bad(yaml).load(&tx).await.unwrap_err();
        assert!(e.to_string().contains(needle), "{needle}: {e}");
    }
    assert!(Fixtures::new().table::<Author>("- not a map").is_err());
    assert!(Fixtures::new().table::<Author>("x: [1]").is_err());
    assert_eq!(
        Fixtures::new()
            .table::<Author>("")
            .unwrap()
            .labels::<Author>()
            .len(),
        0
    );

    // Fixtures written to a database stay when the transaction commits.
    let tx = db.begin().await?;
    fx.load(&tx).await?;
    tx.commit().await?;
    assert_eq!(Post::query().all(db).await?.len(), 2);
    for table in ["fx_posts_tags", "fx_posts", "fx_tags", "fx_authors"] {
        raw::execute(&format!("DROP TABLE {table}")).run(db).await?;
    }
    Ok(())
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    every_check(&db, Dialect::Sqlite).await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = std::env::var("ORM_PG_URL") else {
        eprintln!("fixtures_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    every_check(&db, Dialect::Postgres).await
}
