//! `disable_referential_integrity` and `check_all_foreign_keys_valid` on SQLite
//! (the Postgres rows are in `qr_pg_integrity.rs`; D661).
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::integrity::{check_all_foreign_keys_valid, disable_referential_integrity};
use loco_orm::{raw, Db, Error};

async fn db() -> Db {
    let db = Db::connect("sqlite::memory:").await.unwrap();
    raw::execute("CREATE TABLE ri_parents (id INTEGER PRIMARY KEY)")
        .run()
        .on(&db)
        .await
        .unwrap();
    raw::execute(
        "CREATE TABLE ri_kids (id INTEGER PRIMARY KEY, parent_id INTEGER NOT NULL \
         REFERENCES ri_parents(id))",
    )
    .run()
    .on(&db)
    .await
    .unwrap();
    db
}

#[tokio::test]
async fn disabled_block_allows_orphans_and_restores_enforcement() {
    let db = db().await;
    disable_referential_integrity::<_, _, Error, _>(&db, async || {
        raw::execute("INSERT INTO ri_kids (id, parent_id) VALUES (1, 99)")
            .run()
            .on(&db)
            .await?;
        Ok(())
    })
    .await
    .unwrap();
    // enforcement is back on
    let err = raw::execute("INSERT INTO ri_kids (id, parent_id) VALUES (2, 98)")
        .run()
        .on(&db)
        .await
        .unwrap_err();
    assert!(matches!(err, Error::ForeignKeyViolation(_)), "{err:?}");
}

#[tokio::test]
async fn all_foreign_keys_valid_reports_orphans() {
    let db = db().await;
    check_all_foreign_keys_valid(&db).await.unwrap();
    disable_referential_integrity::<_, _, Error, _>(&db, async || {
        raw::execute("INSERT INTO ri_kids (id, parent_id) VALUES (1, 99)")
            .run()
            .on(&db)
            .await?;
        Ok(())
    })
    .await
    .unwrap();
    // Rails: `StatementInvalid`, "Foreign key violations found: ri_kids" (sqlite3_adapter.rb:297-305).
    let err = check_all_foreign_keys_valid(&db).await.unwrap_err();
    match err {
        Error::Database(e) => assert_eq!(e.message, "Foreign key violations found: ri_kids"),
        other => panic!("{other:?}"),
    }
}
