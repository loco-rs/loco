//! Fixture-file parsing (Rails `FixtureSet::File` and the fixture-file tests of `fixtures_test.rb`):
//! empty and comment-only files, wrong formats, the config row, `DEFAULTS`, label interpolation,
//! broken YAML, a missing file, arrays and a table in a subdirectory. No database is needed to
//! read a file; one test loads rows to see the values land.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::fixtures::Fixtures;
use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::Dialect;

#[model(table_name = "fxf_things")]
pub struct Thing {
    pub id: Id<Thing>,
    pub name: String,
    pub tags: Json<serde_json::Value>,
}

/// PostgreSQL only: a real array column read from a YAML sequence.
#[model(table_name = "fxf_arrays")]
pub struct Arr {
    pub id: Id<Arr>,
    pub tags: Vec<String>,
}

fn thing(yaml: &str) -> Result<Fixtures> {
    Fixtures::new().table::<Thing>(yaml)
}

fn labels(yaml: &str) -> Vec<String> {
    thing(yaml)
        .unwrap()
        .labels::<Thing>()
        .into_iter()
        .map(str::to_string)
        .collect()
}

#[test]
fn empty_and_comment_only_files_have_no_rows() {
    assert!(labels("").is_empty());
    assert!(labels("# nothing here\n").is_empty());
    assert!(labels("---\n").is_empty());
}

#[test]
fn wrong_formats_are_errors() {
    for yaml in [
        "just a string",
        "- a\n- b\n",
        "a_label: a string\n",
        "a:\n  - b\n",
    ] {
        assert!(thing(yaml).is_err(), "{yaml:?} should be refused");
    }
    // Broken YAML names the problem instead of panicking.
    assert!(thing("a: [unclosed\n").is_err());
    assert!(thing("\tbad: tab\n").is_err());
}

#[tokio::test]
async fn erb_is_refused_not_evaluated() -> Result<()> {
    // Only loop forms, loop variables and `with_template` tags are expanded; Ruby is not run.
    let e = thing("a:\n  name: <%= Time.now %>\n  tags: []\n").unwrap_err();
    assert!(e.to_string().contains("ERB is not supported"), "{e}");
    // A loop expands, as in Rails' developers.yml.
    let fx = thing("<% (3..4).each do |i| %>\ndev_<%= i %>:\n  name: fixture_<%= i + 1 %>\n  tags: []\n<% end %>\n")?;
    assert_eq!(fx.labels::<Thing>(), vec!["dev_3", "dev_4"]);
    Ok(())
}

#[test]
fn config_row_is_removed_and_defaults_are_not_a_row() {
    let fx = thing("_fixture:\n  model_class: Thing\nDEFAULTS:\n  name: d\none:\n  tags: [a]\n")
        .unwrap();
    assert_eq!(fx.labels::<Thing>(), ["one"]);
    // A config row naming another model is refused.
    assert!(thing("_fixture:\n  model_class: Other\none:\n  name: x\n").is_err());
}

#[tokio::test]
async fn symbol_keys_are_columns_and_unknown_ones_are_errors() -> Result<()> {
    // `:name:` is how a Ruby symbol key is written in YAML; Rails reads it as the column `name`.
    assert_eq!(labels("one:\n  :name: x\n  tags: []\n"), ["one"]);
    let db = Db::connect("sqlite::memory:").await?;
    let e = thing("one:\n  no_such_column: 1\n")?
        .load()
        .on(&db)
        .await
        .unwrap_err();
    assert!(e.to_string().contains("no_such_column"), "{e}");
    Ok(())
}

#[test]
fn missing_file_is_an_error() {
    let e = Fixtures::new()
        .table_file::<Thing>("/no/such/dir/things.yml")
        .unwrap_err();
    assert!(e.to_string().contains("things.yml"), "{e}");
}

#[test]
fn one_invalid_row_refuses_the_file() {
    assert!(thing("good:\n  name: ok\nbad: not-a-map\n").is_err());
}

async fn every_check(db: &Db, dialect: Dialect) -> Result<()> {
    let (pk, tags) = match dialect {
        Dialect::Sqlite => ("INTEGER PRIMARY KEY", "TEXT"),
        _ => ("bigint PRIMARY KEY", "jsonb"),
    };
    raw::execute("DROP TABLE IF EXISTS fxf_things")
        .run()
        .on(db)
        .await?;
    raw::execute(&format!(
        "CREATE TABLE fxf_things (id {pk}, name text NOT NULL DEFAULT '', tags {tags} NOT NULL)"
    ))
    .run()
    .on(db)
    .await?;
    // YAML arrays land as the column's array; DEFAULTS and $LABEL are merged; labels stay in order.
    let fx = thing(
        "DEFAULTS: &DEFAULTS\n  name: $LABEL!\n  tags: [x, y]\nfirst:\n  <<: *DEFAULTS\nsecond:\n  <<: *DEFAULTS\n  name: custom\n  tags: [z]\n1:\n  <<: *DEFAULTS\n  tags: []\n",
    )?;
    let tx = db.begin().await?;
    assert_eq!(fx.load().on(&tx).await?, 3);
    let first: Thing = fx.get("first").on(&tx).await?;
    assert_eq!(first.name, "first!");
    assert_eq!(first.tags.0, serde_json::json!(["x", "y"]));
    let second: Thing = fx.get("second").on(&tx).await?;
    assert_eq!(second.name, "custom");
    assert_eq!(second.tags.0, serde_json::json!(["z"]));
    // An integer label interpolates as its text.
    let one: Thing = fx.get("1").on(&tx).await?;
    assert_eq!(one.name, "1!");
    assert_eq!(one.tags.0, serde_json::json!([]));
    drop(tx);
    if dialect == Dialect::Postgres {
        // A YAML sequence binds to a real array column.
        raw::execute("DROP TABLE IF EXISTS fxf_arrays")
            .run()
            .on(db)
            .await?;
        raw::execute("CREATE TABLE fxf_arrays (id bigint PRIMARY KEY, tags text[] NOT NULL)")
            .run()
            .on(db)
            .await?;
        let fx = Fixtures::new().table::<Arr>("a:\n  tags: [p, q]\nb:\n  tags: []\n")?;
        let tx = db.begin().await?;
        fx.load().on(&tx).await?;
        let a: Arr = fx.get("a").on(&tx).await?;
        assert_eq!(a.tags, ["p", "q"]);
        let b: Arr = fx.get("b").on(&tx).await?;
        assert!(b.tags.is_empty());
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
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    every_check(&db, Dialect::Postgres).await
}
