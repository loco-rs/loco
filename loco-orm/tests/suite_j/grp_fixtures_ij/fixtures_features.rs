//! The fixtures loader: YAML per table, label references, `DEFAULTS`, `$LABEL`, ids from
//! labels, typed values, the accessor by label and rollback with the transaction. SQLite
//! always, PostgreSQL when `ORM_PG_URL` is set.

#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines
)]

use super::scratch;
use loco_orm::fixtures::{identify, Fixtures};
use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::Dialect;

#[model(table_name = "fx_authors")]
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

#[model(table_name = "fx_tags")]
pub struct Tag {
    pub id: Id<Tag>,
    pub name: String,
}

#[model(table_name = "fx_posts")]
#[belongs_to(author: Author)]
#[has_and_belongs_to_many(tags: Tag, join_table = "fx_posts_tags")]
pub struct Post {
    pub id: Id<Post>,
    pub author_id: Id<Author>,
    pub title: String,
    pub meta: Json<serde_json::Value>,
}

#[model(table_name = "fx_comments")]
pub struct Comment {
    pub id: Id<Comment>,
    pub body: String,
    #[polymorphic(Post, Author)]
    pub commentable: Commentable,
}

const COMMENTS: &str = "
first:
  body: Nice
  commentable: welcome (Post)
second:
  body: Hi
  commentable: david (Author)
";

#[db_enum(int)]
pub enum Status {
    Draft = 0,
    Live = 2,
}

#[model(table_name = "fx_tickets")]
pub struct Ticket {
    pub id: Id<Ticket>,
    pub status: Status,
}

const TICKETS: &str = "
_fixture:
  model_class: fixtures_features::Ticket
  ignore: [template]
template:
  status: draft
one:
  status: live
two:
  status: 0
";

const AUTHORS: &str = "
DEFAULTS: &DEFAULTS
  active: true
  score: 1.5
david:
  <<: *DEFAULTS
  name: David $LABEL
  born: 1979-10-15
mary:
  <<: *DEFAULTS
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
    for table in [
        "fx_comments",
        "fx_tickets",
        "fx_posts_tags",
        "fx_posts",
        "fx_tags",
        "fx_authors",
    ] {
        raw::execute(&format!("DROP TABLE IF EXISTS {table}"))
            .run()
            .on(db)
            .await?;
    }
    raw::execute(&format!(
        "CREATE TABLE fx_authors (id {pk}, name {text} NOT NULL, active {boolean} NOT NULL, born {date}, score {double} NOT NULL, created_at {ts} NOT NULL, updated_at {ts} NOT NULL)"
    ))
    .run().on(db)
    .await?;
    raw::execute(&format!(
        "CREATE TABLE fx_posts (id {pk}, author_id {int} NOT NULL REFERENCES fx_authors(id), title {text} NOT NULL, meta {json} NOT NULL)"
    ))
    .run().on(db)
    .await?;
    raw::execute(&format!(
        "CREATE TABLE fx_comments (id {pk}, body {text} NOT NULL, commentable_type {text} NOT NULL, commentable_id {int} NOT NULL)"
    ))
    .run().on(db)
    .await?;
    raw::execute(&format!(
        "CREATE TABLE fx_tickets (id {pk}, status INTEGER NOT NULL)"
    ))
    .run()
    .on(db)
    .await?;
    raw::execute(&format!(
        "CREATE TABLE fx_tags (id {pk}, name {text} NOT NULL)"
    ))
    .run()
    .on(db)
    .await?;
    raw::execute(&format!(
        "CREATE TABLE fx_posts_tags (post_id {int} NOT NULL, tag_id {int} NOT NULL)"
    ))
    .run()
    .on(db)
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
        assert_eq!(fx.load().on(&tx).await?, 9);
        let david: Author = fx.get("david").on(&tx).await?;
        assert_eq!(david.id.into_inner(), identify("david"));
        assert_eq!(david.name, "David david", "$LABEL is the row's label");
        assert!(david.active, "DEFAULTS fills what the row leaves out");
        assert!((david.score - 1.5).abs() < f64::EPSILON);
        assert_eq!(david.born.unwrap().to_string(), "1979-10-15");
        let mary: Author = fx.get("mary").on(&tx).await?;
        assert!(!mary.active, "a row overrides DEFAULTS");
        assert_eq!(mary.created_at.to_rfc3339(), "2020-01-02T03:04:05+00:00");
        assert_ne!(
            david.created_at, mary.created_at,
            "created_at is the load's clock unless given"
        );

        // A label reference writes the foreign key; the association walks it.
        let welcome: Post = fx.get("welcome").on(&tx).await?;
        assert_eq!(welcome.author_id.into_inner(), identify("david"));
        assert_eq!(welcome.meta.0["tags"][1], "b");
        let author = welcome
            .related(Post::author)
            .first()
            .on(&tx)
            .await?
            .unwrap();
        assert_eq!(author.name, "David david");
        let tags = welcome
            .related(Post::tags)
            .order(Tag::name)
            .all()
            .on(&tx)
            .await?;
        assert_eq!(
            tags.iter().map(|t| t.name.as_str()).collect::<Vec<_>>(),
            ["ORM", "Rust"],
            "inline habtm labels wrote the join rows"
        );
        let second: Post = fx.get("second").on(&tx).await?;
        assert_eq!(second.related(Post::tags).all().on(&tx).await?.len(), 1);
        assert_eq!(Author::query().all().on(&tx).await?.len(), 2);
        assert_eq!(fx.labels::<Post>(), ["welcome", "second"]);
    }
    assert_eq!(
        Author::query().all().on(db).await?.len(),
        0,
        "dropping the transaction rolled the fixtures back"
    );

    // An unknown label is an error naming it; so are a key that is no column and a bad value.
    let tx = db.begin().await?;
    fx.load().on(&tx).await?;
    let e = fx.get::<Author>("nobody").on(&tx).await.unwrap_err();
    assert!(e.to_string().contains("nobody"), "{e}");
    drop(tx);
    for (yaml, needle) in [
        ("x:\n  nope: 1", "has no columns named \"nope\""),
        ("x:\n  name: n\n  active: maybe\n  score: 1\n", "active"),
        (
            "x:\n  name: <%= Time.now %>\n  active: true\n  score: 1\n",
            "ERB",
        ),
        ("x:\n  name: ~\n  active: true\n  score: 1\n", "NOT NULL"),
    ] {
        let tx = db.begin().await?;
        // An unknown ERB expression is refused when the table is added, the rest at load.
        let e = match Fixtures::new().table::<Author>(yaml) {
            Err(e) => e,
            Ok(fx) => fx.load().on(&tx).await.unwrap_err(),
        };
        // PostgreSQL spells it "not-null violation": compare case-insensitively with the hyphen as a space.
        let text = e.to_string().to_lowercase().replace('-', " ");
        assert!(text.contains(&needle.to_lowercase()), "{needle}: {e}");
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

    // Polymorphic references: `label (Type)` fills both columns.
    let poly = fixtures()
        .table::<Comment>(COMMENTS)
        .unwrap()
        .refer_morph("commentable", Comment::commentable);
    let tx = db.begin().await?;
    poly.load().on(&tx).await?;
    let first = poly.get::<Comment>("first").on(&tx).await?;
    assert_eq!(
        first.commentable,
        Commentable::from(Id::<Post>::new(identify("welcome")))
    );
    let second = poly.get::<Comment>("second").on(&tx).await?;
    assert_eq!(
        second.commentable,
        Commentable::from(Id::<Author>::new(identify("david")))
    );
    drop(tx);
    for bad in [
        "x:\n  body: b\n  commentable: welcome\n",
        "x:\n  body: b\n  commentable: ' (Post)'\n",
    ] {
        let tx = db.begin().await?;
        let e = Fixtures::new()
            .table::<Comment>(bad)
            .unwrap()
            .refer_morph("commentable", Comment::commentable)
            .load()
            .on(&tx)
            .await
            .unwrap_err();
        assert!(e.to_string().contains("label (Type)"), "{e}");
    }

    // `_fixture:` (model_class, ignore), enum names, and a file in a subdirectory.
    let dir = scratch::path(format!(
        "loco_orm_fx_{:?}_{}",
        db.dialect(),
        std::process::id()
    ));
    std::fs::create_dir_all(dir.join("blog")).unwrap();
    std::fs::write(dir.join("blog/tickets.yml"), TICKETS).unwrap();
    let names = [("draft", Status::Draft), ("live", Status::Live)];
    let tickets = Fixtures::new()
        .table_file::<Ticket>(dir.join("blog/tickets.yml"))
        .unwrap()
        .enum_names(Ticket::status, &names);
    assert_eq!(tickets.labels::<Ticket>().len(), 2);
    let tx = db.begin().await?;
    tickets.load().on(&tx).await?;
    assert_eq!(
        tickets.get::<Ticket>("one").on(&tx).await?.status,
        Status::Live
    );
    assert_eq!(
        tickets.get::<Ticket>("two").on(&tx).await?.status,
        Status::Draft
    );
    drop(tx);
    // A name that is not a variant lists the variants; a wrong model_class is refused.
    let tx = db.begin().await?;
    let e = Fixtures::new()
        .table::<Ticket>("x:\n  status: nope\n")
        .unwrap()
        .enum_names(Ticket::status, &names)
        .load()
        .on(&tx)
        .await
        .unwrap_err();
    assert!(e.to_string().contains("draft, live"), "{e}");
    drop(tx);
    let e = Fixtures::new()
        .table::<Author>("_fixture:\n  model_class: Ticket\n")
        .unwrap_err();
    assert!(e.to_string().contains("model_class"), "{e}");
    assert!(Fixtures::new()
        .table::<Author>("_fixture:\n  bogus: 1\n")
        .is_err());
    assert!(Fixtures::new()
        .table_file::<Ticket>(dir.join("missing.yml"))
        .is_err());
    std::fs::remove_dir_all(&dir).unwrap();

    // Fixtures written to a database stay when the transaction commits.
    let tx = db.begin().await?;
    fx.load().on(&tx).await?;
    tx.commit().await?;
    assert_eq!(Post::query().all().on(db).await?.len(), 2);
    for table in [
        "fx_comments",
        "fx_posts_tags",
        "fx_posts",
        "fx_tags",
        "fx_authors",
    ] {
        raw::execute(&format!("DROP TABLE {table}"))
            .run()
            .on(db)
            .await?;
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
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("fixtures_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    every_check(&db, Dialect::Postgres).await
}
