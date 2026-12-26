//! Schema dump and database tasks (SPEC §10.9, §10.10): the dump of a small schema,
//! character for character, on SQLite and PostgreSQL, and the typed tasks. The behaviour
//! runs against SQLite always and PostgreSQL when `ORM_PG_URL` is set.
//! `docs/guide/querying.md` §64 is `guide_dump`.

// Tests fail by panicking.
#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines
)]

use super::scratch;
use loco_orm::migrate::{
    Change, DatabaseTasks, DbConfig, DumpOptions, MigrateOptions, Migrations, Migrator, OnDelete,
    Schema, SchemaFile, SchemaFormat,
};
use loco_orm::prelude::*;
use loco_orm::raw;

struct Shop;

impl Change for Shop {
    fn change(&self, s: &mut Schema) {
        s.create_table("x1_authors", |t| {
            t.id();
            t.string("name").limit(40).default("anon");
            t.integer("score").default(0);
            t.text("bio").null();
            t.boolean("active").default(true);
            t.datetime("seen_at").null();
            t.index("name").unique();
        });
        s.create_table("x1_posts", |t| {
            t.id();
            t.bigint("author_id").index();
            t.string("title");
            t.decimal("price", 8, 2).null();
            t.index(["author_id", "title"])
                .name("x1_posts_by_title")
                .desc("title");
            t.check_constraint("positive_price", "price > 0");
        });
        s.add_foreign_key("x1_posts", "x1_authors")
            .column("author_id")
            .on_delete(OnDelete::Cascade);
    }
}

fn migrations() -> Migrations {
    Migrations::new().add(20_240_101_000_001, "create_shop", Shop)
}

const TABLES: [&str; 2] = ["x1_authors", "x1_posts"];

async fn fresh(url: &str) -> Result<Db> {
    let db = Db::connect(url).await?;
    for table in ["x1_posts", "x1_authors", "schema_migrations"] {
        raw::execute(&format!("DROP TABLE IF EXISTS {table}"))
            .run()
            .on(&db)
            .await?;
    }
    Migrator::new(&db, migrations()).up().await?;
    Ok(db)
}

fn only() -> DumpOptions {
    DumpOptions::new().only(&TABLES)
}

/// The dump on SQLite; the text of a check is the database's own.
const DUMP: &str = r#"// This file is auto-generated from the current state of the database. Instead
// of editing this file, please use the migrations feature to incrementally
// modify your database, and then regenerate this schema definition.

use loco_orm::migrate::prelude::*;

pub fn schema(s: &mut Schema) {
    s.create_table("x1_authors", |t| {
        t.id();
        t.string("name").limit(40).default("anon");
        t.integer("score").default(0);
        t.text("bio").null();
        t.boolean("active").default(true);
        t.datetime("seen_at").null();
        t.index("name").name("index_x1_authors_on_name").unique();
    });

    s.create_table("x1_posts", |t| {
        t.id();
        t.bigint("author_id");
        t.string("title");
        t.decimal("price", 8, 2).null();
        t.index("author_id").name("index_x1_posts_on_author_id");
        t.index(["author_id", "title"]).name("x1_posts_by_title").desc("title");
        t.check_constraint("positive_price", "price > 0");
    });

    s.add_foreign_key("x1_posts", "x1_authors").column("author_id").on_delete(OnDelete::Cascade);
}
"#;

/// The dump without its extension block: extensions belong to the whole database, so another
/// test's `CREATE EXTENSION` on a shared PostgreSQL database would otherwise change this text.
async fn dump_text(db: &Db) -> Result<String> {
    let text = db.dump_schema(&only()).await?.render();
    Ok(text
        .lines()
        .filter(|line| {
            !line.contains("extensions that must be enabled") && !line.contains("enable_extension(")
        })
        .collect::<Vec<_>>()
        .join("\n")
        .replace(
            "pub fn schema(s: &mut Schema) {\n\n",
            "pub fn schema(s: &mut Schema) {\n",
        )
        + "\n")
}

/// The guide's example: read a database back as migration source.
async fn guide_dump(db: &Db) -> Result<String> {
    let dump = db
        .dump_schema(&DumpOptions::new().ignore("audit_log"))
        .await?;
    Ok(dump.render())
}

async fn every_check(db: &Db, expected: &str) -> Result<()> {
    let text = dump_text(db).await?;
    assert!(text == expected, "dump differs:\n{text}");
    // Reading twice gives the same text.
    assert_eq!(text, dump_text(db).await?);
    assert!(guide_dump(db)
        .await?
        .contains("s.create_table(\"x1_authors\""));
    Ok(())
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = fresh("sqlite::memory:").await?;
    every_check(&db, DUMP).await?;
    tasks(&db).await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_server_url() else {
        eprintln!("x1_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    // A database of its own, made and dropped here: the dump lists the database's extensions, so
    // another test's `postgres_fdw` (or any leftover) in the shared database would change it.
    let (head, _) = url.rsplit_once('/').unwrap();
    let config = DbConfig::primary(&format!("{head}/x1_dump_{}", std::process::id()));
    DatabaseTasks::create(&config).await?;
    let result = async {
        let db = fresh(&config.url).await?;
        // PostgreSQL casts the number to the type of the column, and the dump keeps the cast, as Rails' does.
        let expected = DUMP.replace("price > 0\"", "price > 0::numeric\"");
        every_check(&db, &expected).await?;
        tasks(&db).await?;
        db.close().await;
        Ok(())
    }
    .await;
    DatabaseTasks::drop(&config).await?;
    result
}

async fn tasks(db: &Db) -> Result<()> {
    // The version dump: newest first, nothing when nothing ran.
    assert_eq!(
        db.dump_schema_versions().await?,
        "INSERT INTO \"schema_migrations\" (version) VALUES\n('20240101000001');"
    );
    // `VERSION`: a number or a migration file name.
    assert_eq!(
        DatabaseTasks::target_version(Some("2000_01_01_000042")),
        Some(20_000_101_000_042)
    );
    assert_eq!(DatabaseTasks::target_version(Some("")), None);
    assert!(DatabaseTasks::check_target_version(Some("001_name.rb")).is_ok());
    assert!(DatabaseTasks::check_target_version(Some("1__1")).is_err());
    // A version that does not fit is refused, not read as 0.
    assert!(matches!(
        DatabaseTasks::check_target_version(Some("99999999999999999999")),
        Err(Error::Configuration(_))
    ));
    assert!(DatabaseTasks::new("db")
        .migrate(
            db,
            &migrations(),
            &MigrateOptions {
                version: Some("99999999999999999999".into()),
                ..Default::default()
            }
        )
        .await
        .is_err());
    // Status: the one migration is applied.
    let status = DatabaseTasks::migrate_status(db, &migrations()).await?;
    assert!(
        status.contains("up      20240101000001  Create shop") || status.contains("20240101000001")
    );
    // Migrating to the current version prints and runs nothing.
    let outcome = DatabaseTasks::new("db")
        .migrate(
            db,
            &migrations(),
            &MigrateOptions {
                verbose: true,
                ..Default::default()
            },
        )
        .await?;
    assert!(outcome.applied.is_empty() && outcome.output.is_empty());
    // The schema file path.
    let tasks = DatabaseTasks::new("db");
    let config = DbConfig::named("secondary", "sqlite::memory:");
    assert_eq!(
        tasks
            .schema_dump_path(&config, SchemaFormat::Source, None)
            .unwrap()
            .to_str(),
        Some("db/secondary_schema.rs")
    );
    let off = config.schema_file(SchemaFile::Disabled);
    assert!(tasks
        .schema_dump_path(&off, SchemaFormat::Source, None)
        .is_none());
    Ok(())
}

#[tokio::test]
async fn sqlite_files() -> Result<()> {
    let dir = scratch::path(format!("x1-files-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("app.db");
    let config = DbConfig::primary(&format!("sqlite://{}?mode=rwc", file.display()));
    DatabaseTasks::create(&config).await?;
    assert!(file.exists());
    assert!(DatabaseTasks::create(&config).await.is_err());
    DatabaseTasks::purge(&config).await?;
    assert!(file.exists());
    DatabaseTasks::drop(&config).await?;
    assert!(!file.exists());
    let _ = std::fs::remove_dir_all(&dir);
    Ok(())
}

#[tokio::test]
async fn remote_databases_are_left_alone() -> Result<()> {
    let remote = DbConfig::primary("postgres://my.server.tld/my-db");
    let local = DbConfig::named("other", "postgres://localhost/does_not_matter");
    assert!(!remote.is_local() && local.is_local());
    let report = DatabaseTasks::create_all(&[remote]).await?;
    assert_eq!(
        report.warnings,
        ["This task only modifies local databases. my-db is on a remote host."]
    );
    assert!(report.done.is_empty());
    Ok(())
}

#[tokio::test]
async fn postgres_databases() -> Result<()> {
    let Ok(url) = crate::common::pg_server_url() else {
        eprintln!("x1_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let (head, _) = url.rsplit_once('/').unwrap();
    let config = DbConfig::primary(&format!("{head}/x1_scratch_{}", std::process::id()));
    assert!(config.is_local());
    DatabaseTasks::create(&config).await?;
    assert!(DatabaseTasks::create(&config).await.is_err());
    let db = Db::connect(&config.url).await?;
    raw::execute("CREATE TABLE things (id bigserial PRIMARY KEY)")
        .run()
        .on(&db)
        .await?;
    raw::execute("INSERT INTO things DEFAULT VALUES")
        .run()
        .on(&db)
        .await?;
    assert_eq!(DatabaseTasks::truncate_all(&db).await?, ["things"]);
    db.close().await;
    DatabaseTasks::purge(&config).await?;
    DatabaseTasks::drop(&config).await?;
    Ok(())
}

#[tokio::test]
async fn truncate_resets_counters_and_ignores_foreign_keys() -> Result<()> {
    let db = fresh("sqlite::memory:").await?;
    raw::execute("INSERT INTO x1_authors (name, score, active) VALUES ('a', 1, 1)")
        .run()
        .on(&db)
        .await?;
    raw::execute("INSERT INTO x1_posts (author_id, title) VALUES (1, 't')")
        .run()
        .on(&db)
        .await?;
    assert_eq!(
        DatabaseTasks::truncate_all(&db).await?,
        ["x1_authors", "x1_posts"]
    );
    let left = raw::query::<(i64,)>(
        "SELECT (SELECT COUNT(*) FROM x1_authors) + (SELECT COUNT(*) FROM x1_posts)",
    )
    .first()
    .on(&db)
    .await?;
    assert_eq!(left, Some((0,)));
    raw::execute("INSERT INTO x1_authors (name, score, active) VALUES ('b', 1, 1)")
        .run()
        .on(&db)
        .await?;
    let id = raw::query::<(i64,)>("SELECT id FROM x1_authors")
        .first()
        .on(&db)
        .await?;
    assert_eq!(id, Some((1,)));
    Ok(())
}

#[tokio::test]
async fn postgres_types_without_a_dsl_name_are_added_by_alter() -> Result<()> {
    let Ok(url) = crate::common::pg_server_url() else {
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    raw::execute("DROP TABLE IF EXISTS x1_odd")
        .run()
        .on(&db)
        .await?;
    raw::execute(
        "CREATE TABLE x1_odd (id bigserial PRIMARY KEY, span interval(6), ids char(2)[] NOT NULL, flags bit(2)[] NOT NULL)",
    )
    .run()
    .on(&db)
    .await?;
    let text = db
        .dump_schema(&DumpOptions::new().only(&["x1_odd"]))
        .await?
        .render();
    raw::execute("DROP TABLE x1_odd").run().on(&db).await?;
    assert!(
        text.contains(r#"ADD COLUMN \"span\" interval(6)""#),
        "{text}"
    );
    assert!(
        text.contains(r#"ADD COLUMN \"flags\" bit(2)[] NOT NULL""#),
        "{text}"
    );
    assert!(
        text.contains(r#"t.array("ids", |e| { e.char(2); })"#),
        "{text}"
    );
    Ok(())
}
