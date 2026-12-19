//! SQLite config rows not pinned elsewhere (unit EA, D2043): `connection_no_db` (an empty
//! config is an error, not a connection) and the three `strict_strings_by_default` rows as
//! typed options: default off, explicit `strict_strings(true)` rejects a double-quoted token
//! that names no column, explicit `strict_strings(false)` accepts it, including in an index.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::{ConnectOptions, Error};

#[tokio::test]
async fn an_empty_config_is_an_error() {
    let out = Db::connect_with(ConnectOptions::new("")).await;
    assert!(
        matches!(
            out,
            Err(Error::Configuration(_) | Error::Unsupported { .. })
        ),
        "{out:?}"
    );
}

async fn index_on_missing_column(strict: Option<bool>) -> Result<u64> {
    let mut o = ConnectOptions::new("sqlite::memory:").max_connections(1);
    if let Some(on) = strict {
        o = o.strict_strings(on);
    }
    let db = Db::connect_with(o).await.unwrap();
    raw::execute("CREATE TABLE testings (id INTEGER PRIMARY KEY)")
        .run()
        .on(&db)
        .await
        .unwrap();
    raw::execute(r#"CREATE INDEX idx_missing ON testings ("non_existent")"#)
        .run()
        .on(&db)
        .await
}

#[tokio::test]
async fn strict_strings_default_true_and_false() {
    // Default and explicit false: the token is read as a string literal, the index builds.
    index_on_missing_column(None).await.unwrap();
    index_on_missing_column(Some(false)).await.unwrap();
    // Explicit true: the same statement names a column that does not exist.
    let e = index_on_missing_column(Some(true)).await.unwrap_err();
    assert!(e.to_string().contains("no such column"), "{e}");
}
