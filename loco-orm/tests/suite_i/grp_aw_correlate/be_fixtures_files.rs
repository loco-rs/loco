//! Fixture files the way Rails reads them (`fixtures_test.rb`, `fixture_set/file_test.rb`):
//! one table from a directory of files at any depth, malformed files named by path, and every
//! unknown column of a table reported in one error. Expectations are the Rails messages.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use super::scratch;
use loco_orm::fixtures::Fixtures;
use loco_orm::prelude::*;
use loco_orm::raw;

#[model(table_name = "bef_parrots")]
pub struct Parrot {
    pub id: Id<Parrot>,
    pub name: String,
}

fn scratch(name: &str) -> scratch::Scratch {
    let dir = scratch::path(format!("bef_{}_{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn write(dir: &std::path::Path, rel: &str, text: &str) -> std::path::PathBuf {
    let path = dir.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, text).unwrap();
    path
}

// test_yml_file_in_subdirectory, test_subsubdir_file_with_arbitrary_name: every `*.yml` under
// the table's directory is part of the table, whatever it is called.
#[test]
fn a_directory_of_files_is_one_table_at_any_depth() {
    let dir = scratch("tree");
    write(&dir, "parrots.yml", "george:\n  name: George\n");
    write(
        &dir,
        "sub/special.yml",
        "sub_special_1:\n  name: In a subdir\n",
    );
    write(
        &dir,
        "sub/sub/arbitrary_name.yml",
        "sub_special_3:\n  name: Deeper\n",
    );
    write(&dir, "sub/notes.txt", "not a fixture file");
    let fx = Fixtures::new().table_dir::<Parrot>(&dir).unwrap();
    let mut labels = fx.labels::<Parrot>();
    labels.sort_unstable();
    assert_eq!(labels, ["george", "sub_special_1", "sub_special_3"]);
}

// A label given in two files keeps the first position and the last row.
#[tokio::test]
async fn a_label_in_two_files_takes_the_later_row() -> Result<()> {
    let dir = scratch("dup");
    write(&dir, "a.yml", "one:\n  name: first\ntwo:\n  name: two\n");
    write(&dir, "b.yml", "one:\n  name: second\n");
    let fx = Fixtures::new().table_dir::<Parrot>(&dir).unwrap();
    assert_eq!(fx.labels::<Parrot>(), ["one", "two"]);
    let db = Db::connect("sqlite::memory:").await?;
    raw::execute("CREATE TABLE bef_parrots (id INTEGER PRIMARY KEY, name text NOT NULL)")
        .run()
        .on(&db)
        .await?;
    fx.load().on(&db).await?;
    let one: Parrot = fx.get("one").on(&db).await?;
    assert_eq!(one.name, "second");
    Ok(())
}

// "No fixture files found for <table>".
#[test]
fn a_directory_without_files_is_an_error() {
    let dir = scratch("empty");
    let e = Fixtures::new().table_dir::<Parrot>(&dir).unwrap_err();
    assert!(
        e.to_string()
            .contains("No fixture files found for bef_parrots"),
        "{e}"
    );
}

// test_dirty_dirty_yaml_file: "fixture is not a hash: <path>".
#[test]
fn a_file_that_is_not_a_hash_is_named_by_path() {
    let dir = scratch("dirty");
    let path = write(&dir, "courses.yml", "- just\n- a list\n");
    let e = Fixtures::new().table_file::<Parrot>(&path).unwrap_err();
    assert!(
        e.to_string()
            .contains(&format!("fixture is not a hash: {}", path.display())),
        "{e}"
    );
}

// test_yaml_file_with_one_invalid_fixture: `fixture key is not a hash: <path>, keys: ["two"]`.
#[test]
fn a_row_that_is_not_a_hash_is_named_with_the_path_and_its_keys() {
    let dir = scratch("invalid");
    let path = write(
        &dir,
        "courses.yml",
        "one:\n  name: x\ntwo: not-a-hash\nthree: 3\n",
    );
    let e = Fixtures::new().table_in::<Parrot>(&dir);
    assert!(e.is_err(), "no bef_parrots.yml in the directory");
    let e = Fixtures::new().table_file::<Parrot>(&path).unwrap_err();
    assert!(
        e.to_string().contains(&format!(
            "fixture key is not a hash: {}, keys: [\"two\", \"three\"]",
            path.display()
        )),
        "{e}"
    );
}

// test_yaml_file_with_invalid_column: one error naming every unknown column of the table.
#[tokio::test]
async fn unknown_columns_are_reported_together() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    raw::execute("CREATE TABLE bef_parrots (id INTEGER PRIMARY KEY, name text NOT NULL)")
        .run()
        .on(&db)
        .await?;
    let fx = Fixtures::new()
        .table::<Parrot>("a:\n  name: x\n  arrr: 1\nb:\n  name: y\n  foobar: 2\n  arrr: 3\n")?;
    let e = fx.load().on(&db).await.unwrap_err();
    assert!(
        e.to_string()
            .contains("table \"bef_parrots\" has no columns named \"arrr\", \"foobar\"."),
        "{e}"
    );
    // Nothing was written.
    let rows: Vec<Parrot> = Parrot::all().on(&db).await?;
    assert!(rows.is_empty());
    Ok(())
}
