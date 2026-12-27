//! `Db::columns_hash` / `column_names` / `reset_column_information` (Rails
//! `schema_cache.columns_hash`, `Model.reset_column_information`): the columns are read once and
//! kept until reset; a column added behind the cache's back does not show; a dump holds them.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::prelude::*;
use loco_orm::raw;

#[tokio::test]
async fn columns_stay_until_reset_and_a_dump_carries_them() {
    let db = Db::connect("sqlite::memory:").await.unwrap();
    raw::execute("CREATE TABLE d1906 (id INTEGER PRIMARY KEY AUTOINCREMENT, name varchar(20) NOT NULL, qty integer NOT NULL DEFAULT 0)")
        .run().on(&db)
        .await
        .unwrap();
    assert_eq!(
        db.column_names("d1906").await.unwrap(),
        ["id", "name", "qty"]
    );
    raw::execute("ALTER TABLE d1906 ADD COLUMN rating integer")
        .run()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(
        db.column_names("d1906").await.unwrap(),
        ["id", "name", "qty"]
    );
    let columns = db.columns_hash("d1906").await.unwrap();
    assert_eq!(columns[2].default.as_deref(), Some("0"));
    assert!(!columns[1].null);
    db.reset_column_information("d1906");
    assert_eq!(
        db.column_names("d1906").await.unwrap(),
        ["id", "name", "qty", "rating"]
    );

    db.add_all_to_schema_cache().await.unwrap();
    let dump = db.dump_schema_cache().await.unwrap();
    db.clear_schema_cache();
    raw::execute("ALTER TABLE d1906 ADD COLUMN extra integer")
        .run()
        .on(&db)
        .await
        .unwrap();
    assert!(db.load_schema_cache(&dump).await.unwrap());
    assert_eq!(
        db.column_names("d1906").await.unwrap(),
        ["id", "name", "qty", "rating"]
    );
    db.clear_schema_cache();
    assert_eq!(
        db.column_names("d1906").await.unwrap(),
        ["id", "name", "qty", "rating", "extra"]
    );
}
