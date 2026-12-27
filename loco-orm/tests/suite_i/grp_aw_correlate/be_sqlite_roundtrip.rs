//! Rails `sqlite3_adapter_test#test_type_cast_should_not_mutate_encoding`: creating a record does
//! not change the value that was written, and the stored bytes come back as written.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::prelude::*;
use loco_orm::raw;

#[model(table_name = "bsr_owners")]
pub struct Owner {
    pub id: Id<Owner>,
    pub name: String,
    pub blob: Vec<u8>,
}

#[tokio::test]
async fn a_written_value_is_unchanged_and_reads_back_as_written() {
    let db = Db::connect("sqlite::memory:").await.unwrap();
    raw::execute(
        "CREATE TABLE bsr_owners (id INTEGER PRIMARY KEY, name text NOT NULL, blob blob NOT NULL)",
    )
    .run()
    .on(&db)
    .await
    .unwrap();
    let name = String::from("héllo \u{1F600}");
    let blob = vec![0u8, 0xFF, 0xFE, b'h', b'i'];
    let (name_before, blob_before) = (name.clone(), blob.clone());
    let owner = Owner::new()
        .set(Owner::name, name.clone())
        .set(Owner::blob, blob.clone())
        .create()
        .on(&db)
        .await
        .unwrap();
    assert_eq!((&name, &blob), (&name_before, &blob_before));
    let found = Owner::find(owner.id).on(&db).await.unwrap();
    assert_eq!(found.name, name_before);
    assert_eq!(found.blob, blob_before);
}

/// Rails' `column.limit` on SQLite: only what the declared type spells in parentheses.
#[tokio::test]
async fn column_limits() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    raw::execute("CREATE TABLE limits (plain integer, whole integer(4), big bigint, name varchar(40), body text(9), flag boolean(1))")
        .run()
        .on(&db)
        .await?;
    let limits: Vec<_> = (db.schema().columns("limits").await?)
        .into_iter()
        .map(|c| c.limit)
        .collect();
    assert_eq!(limits, [None, Some(4), None, Some(40), Some(9), Some(1)]);
    Ok(())
}
