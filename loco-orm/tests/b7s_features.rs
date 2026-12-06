//! One schema catalog reader (D160, SPEC §10.7, §10.9): `db.schema().table(t)` is the
//! dump's table, whole-schema reads send one statement per kind of object, and migration
//! status has a name (`MigrationState`) and a table. The behaviour runs against SQLite always
//! and PostgreSQL when `ORM_PG_URL` is set. `docs/guide/querying.md` §56 is `guide_table`,
//! `docs/guide/migrations.md` §5.1 is `guide_status`.

// Tests fail by panicking.
#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines
)]

use std::sync::{Arc, Mutex};

use loco_orm::migrate::reflect::{DbTable, Reflect as _};
use loco_orm::migrate::{
    Change, DumpOptions, MigrationState, Migrations, Migrator, OnDelete, Schema,
};
use loco_orm::prelude::*;
use loco_orm::raw;

struct Shop;

impl Change for Shop {
    fn change(&self, s: &mut Schema) {
        s.create_table("b7s_authors", |t| {
            t.id();
            t.string("name").limit(40).default("anon");
            t.integer("score").default(0);
            t.text("bio").null();
            t.boolean("active").default(true);
            t.index("name").unique();
        });
        s.create_table("b7s_posts", |t| {
            t.id();
            t.big_integer("author_id").index();
            t.string("title");
            t.decimal("price", 8, 2).null();
            t.index(["author_id", "title"])
                .name("b7s_posts_by_title")
                .desc("title");
            t.check("positive_price", "price > 0");
        });
        s.add_foreign_key("b7s_posts", "author_id", "b7s_authors", "id")
            .on_delete(OnDelete::Cascade);
    }
}

struct CreatePosts;
struct AddTags;
struct AddNotes;

impl Change for CreatePosts {
    fn change(&self, s: &mut Schema) {
        s.create_table("b7s_s_posts", |t| {
            t.id();
        });
    }
}

impl Change for AddTags {
    fn change(&self, s: &mut Schema) {
        s.create_table("b7s_s_tags", |t| {
            t.id();
        });
    }
}

impl Change for AddNotes {
    fn change(&self, s: &mut Schema) {
        s.create_table("b7s_s_notes", |t| {
            t.id();
        });
    }
}

const TABLES: [&str; 2] = ["b7s_authors", "b7s_posts"];

async fn drop_all(db: &Db) -> Result<()> {
    for table in [
        "b7s_posts",
        "b7s_authors",
        "b7s_t5",
        "b7s_t4",
        "b7s_t3",
        "b7s_t2",
        "b7s_t1",
        "b7s_s_posts",
        "b7s_s_tags",
        "b7s_s_notes",
        "schema_migrations",
    ] {
        raw::execute(&format!("DROP TABLE IF EXISTS {table}"))
            .run(db)
            .await?;
    }
    Ok(())
}

/// The statements `run` sends, from the statement hook.
async fn statements<F, Fut, T>(db: &Db, run: F) -> Result<(T, Vec<String>)>
where
    F: FnOnce() -> Fut,
    Fut: std::future::Future<Output = Result<T>>,
{
    let seen = Arc::new(Mutex::new(Vec::new()));
    let sink = seen.clone();
    db.on_statement(move |event| sink.lock().unwrap().push(event.sql().to_owned()));
    let out = run().await?;
    let log = seen.lock().unwrap().clone();
    db.on_statement(|_| {});
    Ok((out, log))
}

// -- schema().table(t) is the dump's table ---------------------------------------------

/// The guide's example: one table in one value, the same one the dump holds.
async fn guide_table(db: &Db) -> Result<()> {
    let books: DbTable = db
        .schema()
        .table("b7s_posts")
        .await?
        .expect("b7s_posts exists");
    assert_eq!(books.primary_key(), ["id"]);
    assert!(books
        .indexes
        .iter()
        .any(|i| i.columns == ["author_id", "title"] && i.desc == ["title"]));
    let dump = db.dump_schema(&DumpOptions::new().only(&TABLES)).await?;
    assert_eq!(
        dump.tables.iter().find(|t| t.name == "b7s_posts"),
        Some(&books)
    );
    Ok(())
}

async fn schema_table_equals_dump_table(db: &Db) -> Result<()> {
    let dump = db.dump_schema(&DumpOptions::new().only(&TABLES)).await?;
    assert_eq!(dump.tables.len(), 2);
    for table in &dump.tables {
        let read = db
            .schema()
            .table(&table.name)
            .await?
            .expect("the table exists");
        assert_eq!(&read, table, "{}", table.name);
    }
    assert!(db.schema().table("b7s_missing").await?.is_none());
    // The per-object readers are projections of the same table.
    let posts = db.schema().table("b7s_posts").await?.unwrap();
    assert_eq!(db.schema().columns("b7s_posts").await?, posts.columns);
    assert_eq!(db.schema().indexes("b7s_posts").await?, posts.indexes);
    assert_eq!(
        db.schema().check_constraints("b7s_posts").await?,
        posts.checks
    );
    assert_eq!(
        db.schema().foreign_keys("b7s_posts").await?,
        posts.foreign_keys
    );
    assert_eq!(db.schema().primary_key("b7s_posts").await?, ["id"]);
    let key = &posts.foreign_keys[0];
    assert_eq!(
        (key.to_table.as_str(), key.columns.as_slice()),
        ("b7s_authors", ["author_id".to_owned()].as_slice())
    );
    let authors = db.schema().table("b7s_authors").await?.unwrap();
    let name = authors.columns.iter().find(|c| c.name == "name").unwrap();
    assert_eq!(
        name.default_sql.as_deref().map(|d| d.contains("anon")),
        Some(true)
    );
    assert!(
        authors
            .columns
            .iter()
            .find(|c| c.name == "id")
            .unwrap()
            .identity
    );
    assert!(authors.columns.iter().all(|c| c.generated.is_none()));
    guide_table(db).await
}

// -- one statement per kind -------------------------------------------------------------

async fn five_tables(db: &Db) -> Result<()> {
    for n in 1..=5 {
        let prev = if n == 1 {
            String::new()
        } else {
            format!(", prev_id INTEGER REFERENCES b7s_t{}(id)", n - 1)
        };
        raw::execute(&format!(
            "CREATE TABLE b7s_t{n} (id INTEGER PRIMARY KEY, \
             label TEXT NOT NULL CHECK (length(label) > 0){prev})"
        ))
        .run(db)
        .await?;
        raw::execute(&format!("CREATE INDEX b7s_t{n}_label ON b7s_t{n} (label)"))
            .run(db)
            .await?;
    }
    Ok(())
}

async fn one_statement_per_kind(db: &Db) -> Result<()> {
    five_tables(db).await?;
    let (everything, whole) = statements(db, || async { db.schema().all_tables().await }).await?;
    // The database may hold other tests' tables.
    let tables: Vec<&DbTable> = everything
        .iter()
        .filter(|t| t.name.starts_with("b7s_t"))
        .collect();
    assert_eq!(tables.len(), 5);
    assert!(tables
        .iter()
        .all(|t| t.columns.len() >= 2 && t.indexes.len() == 1 && t.checks.len() == 1));
    // The foreign keys are in: four of the five tables have a `prev_id`.
    assert_eq!(
        tables.iter().map(|t| t.foreign_keys.len()).sum::<usize>(),
        4
    );
    let kinds = if db.dialect() == Dialect::Postgres {
        // tables, columns, indexes, foreign keys, checks, unique constraints, exclusions
        7
    } else {
        // tables, create text, columns, indexes, foreign keys
        5
    };
    assert_eq!(whole.len(), kinds, "{whole:#?}");
    let mut distinct = whole.clone();
    distinct.sort();
    distinct.dedup();
    assert_eq!(distinct.len(), kinds, "each kind once: {whole:#?}");
    // One table reads the same statements, the name bound as the filter.
    let (one, single) = statements(db, || async { db.schema().table("b7s_t3").await }).await?;
    assert_eq!(single, whole);
    assert_eq!(
        one.as_ref(),
        tables.iter().find(|t| t.name == "b7s_t3").copied()
    );
    Ok(())
}

// -- status -----------------------------------------------------------------------------

fn all() -> Migrations {
    Migrations::new()
        .add(20_240_101, "create_posts", CreatePosts)
        .add(20_240_102, "add_tags", AddTags)
        .add(20_240_103, "add_notes", AddNotes)
}

/// The guide's example: the `db:migrate:status` table.
async fn guide_status(db: &Db) -> Result<String> {
    Migrator::new(db, all()).status_table().await
}

async fn status_display_and_table(db: &Db) -> Result<()> {
    let m = Migrator::new(db, all());
    let pending = m.status().await?;
    assert!(pending.iter().all(|s| s.state == MigrationState::Pending));
    assert_eq!(
        pending[0].to_string(),
        "  down    20240101        Create posts"
    );
    m.up_to(20_240_102).await?;
    assert_eq!(
        guide_status(db).await?,
        " Status   Migration ID    Migration Name\n\
         --------------------------------------------------\n\
         \u{20}  up     20240101        Create posts\n\
         \u{20}  up     20240102        Add tags\n\
         \u{20} down    20240103        Add notes\n"
    );
    // Applied here, absent from the code: `Missing`.
    let without_tags = Migrations::new()
        .add(20_240_101, "create_posts", CreatePosts)
        .add(20_240_103, "add_notes", AddNotes);
    let table = Migrator::new(db, without_tags).status_table().await?;
    assert_eq!(
        table,
        " Status   Migration ID    Migration Name\n\
         --------------------------------------------------\n\
         \u{20}  up     20240101        Create posts\n\
         \u{20}  up     20240102        ********** NO FILE **********\n\
         \u{20} down    20240103        Add notes\n"
    );
    assert_eq!(MigrationState::Dirty.word(), "dirty");
    Ok(())
}

// -- both dialects ----------------------------------------------------------------------

async fn every_check(db: &Db) -> Result<()> {
    drop_all(db).await?;
    Migrator::new(
        db,
        Migrations::new().add(20_240_101_000_001, "create_shop", Shop),
    )
    .up()
    .await?;
    schema_table_equals_dump_table(db).await?;
    drop_all(db).await?;
    one_statement_per_kind(db).await?;
    drop_all(db).await?;
    status_display_and_table(db).await?;
    drop_all(db).await
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    every_check(&db).await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = std::env::var("ORM_PG_URL") else {
        eprintln!("b7s_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    every_check(&db).await
}
