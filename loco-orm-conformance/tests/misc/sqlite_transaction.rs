//! `adapters/sqlite3/transaction_test.rb` and `sqlite3_create_folder_test.rb` (unit XE, D2400).
//! `flags: SHAREDCACHE` is `ConnectOptions::shared_cache(true)`; `conn.transaction(isolation:)`
//! is `Db::transaction_with(TxOptions::isolation(..))`. Rails opens the `BEGIN` lazily
//! (`materialize_transactions`); here it is sent when the transaction starts, so what Rails reads
//! "before materialize" is read before the transaction is opened.
use loco_orm::raw;
use loco_orm::{ConnectOptions, Db, Error, Isolation, TxOptions};
use loco_orm_conformance::prelude::*;

fn scratch(tag: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("xe_sqtx_{tag}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

async fn open(path: &std::path::Path, shared: bool) -> Db {
    Db::connect_with(
        ConnectOptions::new(format!("sqlite://{}", path.display()))
            .max_connections(1)
            .shared_cache(shared),
    )
    .await
    .unwrap()
}

async fn read_uncommitted(on: &impl Executor) -> bool {
    raw::query::<(i64,)>("PRAGMA read_uncommitted")
        .one()
        .on(on)
        .await
        .unwrap()
        .0
        != 0
}

fn ru() -> TxOptions {
    TxOptions::new().isolation(Isolation::ReadUncommitted)
}

#[tokio::test]
async fn adapters__sqlite3__transaction__test_shared_cached_is_true_when_cache_mode_is_enabled() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let db = open(&scratch("sc1").join("db.sqlite3"), true).await;
    check("L8", &db.shared_cache());
}

#[tokio::test]
async fn adapters__sqlite3__transaction__test_shared_cached_is_false_when_cache_mode_is_disabled() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let db = open(&scratch("sc0").join("db.sqlite3"), false).await;
    // `refute_predicate` records whether the assertion held.
    check("L16", &!db.shared_cache());
}

#[tokio::test]
async fn adapters__sqlite3__transaction__test_raises_when_trying_to_open_a_transaction_in_a_isolation_level_other_than_read_uncommitted(
) {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let db = open(&scratch("iso").join("db.sqlite3"), false).await;
    // `isolation: :something` is not a level; the nearest typed one SQLite lacks is `Serializable`.
    let out = db
        .transaction_with(
            TxOptions::new().isolation(Isolation::Serializable),
            async |_| Ok::<_, Error>(()),
        )
        .await;
    check_err("L22", &out);
}

#[tokio::test]
async fn adapters__sqlite3__transaction__test_raises_when_trying_to_open_a_read_uncommitted_transaction_but_shared_cache_mode_is_turned_off(
) {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let db = open(&scratch("noshare").join("db.sqlite3"), false).await;
    let out = db
        .transaction_with(ru(), async |_| Ok::<_, Error>(()))
        .await;
    // L32: Rails raises a bare `StandardError`; here it is the typed `TransactionIsolation`, which
    // `oracle/mappings.toml` does not list for `StandardError`, so only the message (L38) is compared.
    let reason = match &out {
        Err(Error::TransactionIsolation(reason)) => Some(*reason),
        _ => None,
    };
    check("L38", &reason);
}

#[tokio::test]
async fn adapters__sqlite3__transaction__test_opens_a_read_uncommitted_transaction() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let path = scratch("ru").join("db.sqlite3");
    let conn1 = open(&path, true).await;
    raw::execute("CREATE TABLE zines (id INTEGER PRIMARY KEY AUTOINCREMENT, title varchar)")
        .run()
        .on(&conn1)
        .await
        .unwrap();
    let conn2 = open(&path, true).await;
    let seen = std::sync::Mutex::new(None);
    let seen_ref = &seen;
    // `raise ActiveRecord::Rollback`: the block ends in an error and the insert is rolled back.
    let _ = conn1
        .transaction(async |tx1| {
            raw::execute("INSERT INTO zines (title) VALUES ('foo')")
                .run()
                .on(tx1)
                .await?;
            let rows = conn2
                .transaction_with(ru(), async |tx2| {
                    Ok::<_, Error>(
                        raw::select_all("SELECT * FROM zines WHERE title = 'foo'")
                            .run()
                            .on(tx2)
                            .await?
                            .to_a(),
                    )
                })
                .await?;
            *seen_ref.lock().unwrap() = Some(rows);
            Err::<(), Error>(Error::Configuration("rollback".into()))
        })
        .await;
    check("L51", &seen.into_inner().unwrap());
}

async fn rollback_or_commit(
    rollback: bool,
    line_in: &str,
    line_mid: &str,
    line_after: &str,
    key_before: &str,
) {
    let _ = (line_in, key_before);
    let path = scratch(if rollback { "rb" } else { "cm" }).join("db.sqlite3");
    let db = open(&path, true).await;
    // Rails' `refute(read_uncommitted?)` inside the not-yet-materialized transaction.
    let before = read_uncommitted(&db).await;
    check(line_in, &before);
    let _ = db
        .transaction_with(ru(), async |tx| {
            check(line_mid, &read_uncommitted(tx).await);
            if rollback {
                Err(Error::Configuration("rollback".into()))
            } else {
                Ok(())
            }
        })
        .await;
    check(line_after, &read_uncommitted(&db).await);
}

#[tokio::test]
async fn adapters__sqlite3__transaction__test_reset_the_read_uncommitted_pragma_when_a_transaction_is_rolled_back(
) {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    rollback_or_commit(true, "L64", "L66", "L71", "").await;
}

#[tokio::test]
async fn adapters__sqlite3__transaction__test_reset_the_read_uncommitted_pragma_when_a_transaction_is_committed(
) {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    rollback_or_commit(false, "L79", "L81", "L84", "").await;
}

#[tokio::test]
async fn adapters__sqlite3__transaction__test_set_the_read_uncommitted_pragma_to_its_previous_value(
) {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    // `raw_connection.read_uncommitted = true` before the transaction opens.
    let path = scratch("prev").join("db.sqlite3");
    let db = Db::connect_with(
        ConnectOptions::new(format!("sqlite://{}", path.display()))
            .max_connections(1)
            .shared_cache(true)
            .pragma("read_uncommitted", "1"),
    )
    .await
    .unwrap();
    check("L93", &read_uncommitted(&db).await);
    let _ = db
        .transaction_with(ru(), async |tx| {
            check("L95", &read_uncommitted(tx).await);
            Ok::<_, Error>(())
        })
        .await;
    check("L98", &read_uncommitted(&db).await);
}

#[tokio::test]
async fn adapters__sqlite3__sqlite3_create_folder__test_sqlite_creates_directory() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let dir = scratch("folder");
    let db = Db::connect(&format!("sqlite://{}/db/foo.sqlite3", dir.display()))
        .await
        .unwrap();
    check("L19", &dir.join("db").is_dir());
    check("L20", &dir.join("db/foo.sqlite3").exists());
    db.close().await;
}
