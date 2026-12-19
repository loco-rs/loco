//! Rails `sqlite3_adapter_test` pragma overrides not pinned elsewhere (unit XB, D1833):
//! `test_overriding_default_{foreign_keys,synchronous,journal_mode,journal_size_limit,mmap_size,
//! cache_size}_pragma` on both a file and an in-memory database, the Rails spellings of a
//! boolean (`false`, `0`, `off`) and a number given as text, and a malformed value that errors.
//! SQLite always; on PostgreSQL (with `ORM_PG_URL`) every one of these options is refused as
//! `Error::Unsupported`, never silently ignored.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use super::scratch;
use loco_orm::raw;
use loco_orm::{ConnectOptions, Db, Error, JournalMode, Synchronous};

fn dir(name: &str) -> scratch::Scratch {
    let d = scratch::path(format!("xb_sqlite_{name}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

async fn value(db: &Db, name: &str) -> String {
    raw::query::<(String,)>(&format!("PRAGMA {name}"))
        .one()
        .on(db)
        .await
        .unwrap()
        .0
}

/// Both Rails helpers: `with_memory_connection` and `with_file_connection`.
async fn both(
    tag: &str,
    opts: impl Fn(ConnectOptions) -> ConnectOptions,
) -> Result<Vec<Db>, Error> {
    let memory = Db::connect_with(opts(ConnectOptions::new("sqlite::memory:"))).await?;
    let file = dir(tag).join("db.sqlite3");
    let file = Db::connect_with(opts(ConnectOptions::new(format!(
        "sqlite://{}",
        file.display()
    ))))
    .await?;
    Ok(vec![memory, file])
}

#[tokio::test]
async fn foreign_keys_default_on_and_every_false_spelling_turns_them_off() {
    for db in both("fk_default", |o| o).await.unwrap() {
        assert_eq!(value(&db, "foreign_keys").await, "1");
    }
    for spelling in ["false", "0", "off", "no"] {
        for db in both("fk_off", |o| o.pragma("foreign_keys", spelling))
            .await
            .unwrap()
        {
            assert_eq!(value(&db, "foreign_keys").await, "0", "{spelling}");
        }
    }
    // The override is really off: an orphan row is accepted.
    let db = Db::connect_with(ConnectOptions::new("sqlite::memory:").pragma("foreign_keys", "0"))
        .await
        .unwrap();
    for sql in [
        "CREATE TABLE xb_p (id INTEGER PRIMARY KEY)",
        "CREATE TABLE xb_c (id INTEGER PRIMARY KEY, p_id INTEGER REFERENCES xb_p(id))",
        "INSERT INTO xb_c (p_id) VALUES (99)",
    ] {
        raw::execute(sql).run().on(&db).await.unwrap();
    }
}

#[tokio::test]
async fn synchronous_override_in_memory_and_file() {
    for (typed, spelled, number) in [
        (Synchronous::Full, "full", "2"),
        (Synchronous::Off, "off", "0"),
    ] {
        for db in both("sync_typed", |o| o.synchronous(typed)).await.unwrap() {
            assert_eq!(value(&db, "synchronous").await, number);
        }
        // The pragma spelled as text, and as the number the pragma reports.
        for text in [spelled, number] {
            for db in both("sync_text", |o| o.pragma("synchronous", text))
                .await
                .unwrap()
            {
                assert_eq!(value(&db, "synchronous").await, number, "{text}");
            }
        }
    }
    // `false` is no synchronous level: Rails' "unrecognized synchronous false".
    for bad in ["false", "no_such_level"] {
        let r = both("sync_bad", |o| o.pragma("synchronous", bad)).await;
        assert!(
            matches!(&r, Err(Error::Configuration(m)) if m.contains("unrecognized synchronous")),
            "{bad}: {r:?}"
        );
    }
}

#[tokio::test]
async fn journal_mode_in_memory_stays_memory_and_a_file_takes_the_override() {
    // An in-memory database is always in `memory` journal mode, whatever is asked.
    let mem =
        Db::connect_with(ConnectOptions::new("sqlite::memory:").journal_mode(JournalMode::Delete))
            .await
            .unwrap();
    assert_eq!(value(&mem, "journal_mode").await, "memory");
    let mem =
        Db::connect_with(ConnectOptions::new("sqlite::memory:").pragma("journal_mode", "delete"))
            .await
            .unwrap();
    assert_eq!(value(&mem, "journal_mode").await, "memory");
    // `journal_mode => 0` and `false` are not modes: "unrecognized journal_mode 0 / false".
    for bad in ["0", "false"] {
        let r = both("journal_bad", |o| o.pragma("journal_mode", bad)).await;
        assert!(
            matches!(&r, Err(Error::Configuration(m)) if m.contains("unrecognized journal_mode")),
            "{bad}: {r:?}"
        );
    }

    let file = dir("journal").join("j.sqlite3");
    let url = format!("sqlite://{}", file.display());
    let default = Db::connect(&url).await.unwrap();
    assert_eq!(value(&default, "journal_mode").await, "wal");
    drop(default);
    for (mode, want) in [
        (JournalMode::Delete, "delete"),
        (JournalMode::Truncate, "truncate"),
    ] {
        let db = Db::connect_with(ConnectOptions::new(&url).journal_mode(mode))
            .await
            .unwrap();
        assert_eq!(value(&db, "journal_mode").await, want);
    }
    let db = Db::connect_with(ConnectOptions::new(&url).pragma("journal_mode", "persist"))
        .await
        .unwrap();
    assert_eq!(value(&db, "journal_mode").await, "persist");
}

#[tokio::test]
async fn numeric_pragmas_take_a_number_or_its_text_in_memory_and_file() {
    for (name, first, second) in [
        ("journal_size_limit", "100", "200"),
        ("mmap_size", "1000", "2000"),
        ("cache_size", "1000", "3000"),
    ] {
        for value_set in [first, second] {
            let dbs = both(name, |o| o.pragma(name, value_set)).await.unwrap();
            // An in-memory database never has an mmap_size: the pragma answers no row.
            if name == "mmap_size" {
                let rows = raw::query::<(String,)>("PRAGMA mmap_size")
                    .all()
                    .on(&dbs[0])
                    .await
                    .unwrap();
                assert!(rows.is_empty(), "{rows:?}");
            } else {
                assert_eq!(value(&dbs[0], name).await, value_set, "{name} in memory");
            }
            assert_eq!(value(&dbs[1], name).await, value_set, "{name} on a file");
        }
        // `false` is no number (Rails: undefined method `to_i`), nor is any other word.
        for bad in ["false", "many"] {
            let r = both("numeric_bad", |o| o.pragma(name, bad)).await;
            assert!(matches!(r, Err(Error::Configuration(_))), "{name}={bad}");
        }
    }
    // A malformed value is refused when the connection opens, in memory and on a file.
    for name in [
        "journal_size_limit",
        "mmap_size",
        "cache_size",
        "synchronous",
    ] {
        let r = both("malformed", |o| o.pragma(name, "1; DROP TABLE x")).await;
        assert!(matches!(r, Err(Error::Configuration(_))), "{name}: {r:?}");
    }
}

#[tokio::test]
async fn sqlite_only_options_are_refused_on_postgres() {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("skip postgres: ORM_PG_URL not set");
        return;
    };
    for options in [
        ConnectOptions::new(&url).pragma("foreign_keys", "0"),
        ConnectOptions::new(&url).synchronous(Synchronous::Full),
        ConnectOptions::new(&url).journal_mode(JournalMode::Delete),
    ] {
        let r = Db::connect_with(options).await;
        assert!(matches!(r, Err(Error::Unsupported { .. })), "{:?}", r.err());
    }
}
