//! Fixture rows Rails tests in `fixtures_test.rb` / `fixture_set/file_test.rb` that no other
//! fixtures test spells out: a label under an association whose key is not the target's primary
//! key (`PrimaryKeyErrorTest`), an invalid `_fixture` section, and a file read by path with its
//! labels and ids (`FileTest#test_open` / `test_names` / `test_values`).
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use super::scratch;
use loco_orm::fixtures::Fixtures;
use loco_orm::prelude::*;
use loco_orm::raw;

#[model(table_name = "bfr_authors")]
pub struct Author {
    pub id: Id<Author>,
    pub name: String,
}

#[model(table_name = "bfr_essays")]
pub struct Essay {
    pub id: Id<Essay>,
    pub name: String,
}

/// `belongs_to :owned_essay, primary_key: :name`: the reference holds the essay's `name`.
#[model(table_name = "bfr_owners")]
#[belongs_to(essay: Essay, foreign_key = essay_name, primary_key = name)]
pub struct Owner {
    pub id: Id<Owner>,
    pub essay_name: Option<String>,
}

fn scratch(name: &str) -> scratch::Scratch {
    let dir = scratch::path(format!("bfr_{}_{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

// PrimaryKeyErrorTest#test_generates_the_correct_value: `essay: a_modest_proposal` cannot be a
// label when the association compares on `name`, so Rails raises `PrimaryKeyError` ("Unable to
// set ...") and names the column to give instead.
#[tokio::test]
async fn a_label_under_a_custom_key_association_is_refused() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    raw::execute("CREATE TABLE bfr_owners (id INTEGER PRIMARY KEY, essay_name text)")
        .run()
        .on(&db)
        .await?;
    let fx = Fixtures::new()
        .table::<Owner>("david:\n  essay: a_modest_proposal\n")?
        .refer(Owner::essay);
    let e = fx.load().on(&db).await.unwrap_err().to_string();
    assert!(
        e.contains("Unable to set essay to a_modest_proposal"),
        "{e}"
    );
    assert!(e.contains("custom primary key (name)"), "{e}");
    assert!(e.contains("associated table's primary key (id)"), "{e}");
    assert!(e.contains("essay_name: **value**"), "{e}");
    assert!(e.contains("associated Essay record"), "{e}");

    // The column itself is an ordinary value.
    let plain = Fixtures::new().table::<Owner>("david:\n  essay_name: a_modest_proposal\n")?;
    assert_eq!(plain.load().on(&db).await?, 1);
    Ok(())
}

// FileTest#test_wrong_config_row: an `_fixture` section Rails refuses is named "Invalid
// `_fixture` section", with the offending key or the file.
#[test]
fn an_invalid_config_row_is_named() {
    let e = Fixtures::new()
        .table::<Author>("_fixture:\n  class_name: Foo\n")
        .unwrap_err()
        .to_string();
    assert!(e.contains("Invalid `_fixture` section"), "{e}");
    assert!(e.contains("class_name"), "{e}");

    let dir = scratch("config");
    let path = dir.join("authors.yml");
    std::fs::write(&path, "_fixture: nope\n").unwrap();
    let e = Fixtures::new()
        .table_file::<Author>(&path)
        .unwrap_err()
        .to_string();
    assert!(
        e.contains("Invalid `_fixture` section: `_fixture` must be a hash"),
        "{e}"
    );
    assert!(e.contains("authors.yml"), "{e}");
}

// FileTest#test_open / test_open_with_block / test_names / test_values / test_empty_file: a file
// read by path yields its labels in order and its rows; an empty file yields none.
#[tokio::test]
async fn a_file_read_by_path_has_its_labels_and_values() -> Result<()> {
    let dir = scratch("file");
    let path = dir.join("authors.yml");
    std::fs::write(
        &path,
        "signals37:\n  id: 1\n  name: Signals\nunknown:\n  id: 2\n  name: Unknown\n\
         last_account:\n  id: 4\n  name: Last\n",
    )
    .unwrap();
    let fx = Fixtures::new().table_file::<Author>(&path)?;
    assert_eq!(
        fx.labels::<Author>(),
        ["signals37", "unknown", "last_account"]
    );

    let db = Db::connect("sqlite::memory:").await?;
    raw::execute("CREATE TABLE bfr_authors (id INTEGER PRIMARY KEY, name text NOT NULL)")
        .run()
        .on(&db)
        .await?;
    assert_eq!(fx.load().on(&db).await?, 3);
    let mut ids: Vec<i64> = fx
        .all::<Author, _>().on(&db)
        .await?
        .into_iter()
        .map(|a| a.id.into_inner())
        .collect();
    ids.sort_unstable();
    assert_eq!(ids, [1, 2, 4]);

    let empty = dir.join("empty.yml");
    std::fs::write(&empty, "").unwrap();
    let none = Fixtures::new().table_file::<Author>(&empty)?;
    assert!(none.labels::<Author>().is_empty());
    Ok(())
}

// FixturesTest#test_yaml_file_with_symbol_columns: `:id:` / `:name:` keys are the columns, and
// a row is loaded with them. FoxyFixturesTest#test_supports_label_interpolation_for_integer_label:
// `$LABEL` in a row whose label is an integer.
#[tokio::test]
async fn symbol_keys_load_and_an_integer_label_interpolates() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    raw::execute("CREATE TABLE bfr_authors (id INTEGER PRIMARY KEY, name text NOT NULL)")
        .run()
        .on(&db)
        .await?;
    let fx = Fixtures::new().table::<Author>(
        "first:\n  :id: 7\n  :name: Symbol\nsecond:\n  name: label is $LABEL\n12:\n  name: label is $LABEL\n",
    )?;
    assert_eq!(fx.load().on(&db).await?, 3);
    let first = fx.get::<Author, _>("first").on(&db).await?;
    assert_eq!((first.id.into_inner(), first.name.as_str()), (7, "Symbol"));
    assert_eq!(
        fx.get::<Author, _>("second").on(&db).await?.name,
        "label is second"
    );
    assert_eq!(fx.get::<Author, _>("12").on(&db).await?.name, "label is 12");
    Ok(())
}

#[model(table_name = "bfr_cpk_orders", primary_key = (shop_id, id))]
pub struct CpkOrder {
    pub shop_id: i64,
    pub id: i64,
    pub status: String,
}

#[tokio::test]
async fn a_composite_key_row_is_found_by_label() {
    use loco_orm::fixtures::composite_identify;
    let db = Db::connect("sqlite::memory:").await.unwrap();
    raw::execute(
        "CREATE TABLE bfr_cpk_orders (shop_id integer NOT NULL, id integer NOT NULL, \
         status text NOT NULL, PRIMARY KEY (shop_id, id))",
    )
    .run()
    .on(&db)
    .await
    .unwrap();
    let fx = Fixtures::new()
        .table::<CpkOrder>(
            "
generated:
  status: a
given:
  shop_id: 7
  id: 9
  status: b
partial:
  shop_id: 3
  status: c
",
        )
        .unwrap();
    fx.load().on(&db).await.unwrap();
    // The ids Rails generates for a composite key, one per column, both distinct.
    let ids = composite_identify("generated", 2);
    assert_eq!(
        fx.composite_key::<CpkOrder>("generated").unwrap().0,
        (ids[0], ids[1])
    );
    assert_ne!(ids[0], ids[1]);
    assert_eq!(fx.composite_key::<CpkOrder>("given").unwrap().0, (7, 9));
    // A partially filled row keeps what it gives and generates the rest.
    let ids = composite_identify("partial", 2);
    assert_eq!(
        fx.composite_key::<CpkOrder>("partial").unwrap().0,
        (3, ids[1])
    );
    let row = fx.get_composite::<CpkOrder, _>("given").on(&db).await.unwrap();
    assert_eq!((row.shop_id, row.id, row.status.as_str()), (7, 9, "b"));
    let row = fx
        .get_composite::<CpkOrder, _>("partial").on(&db)
        .await
        .unwrap();
    assert_eq!(row.status, "c");
    assert!(fx.get_composite::<CpkOrder, _>("nope").on(&db).await.is_err());
}
