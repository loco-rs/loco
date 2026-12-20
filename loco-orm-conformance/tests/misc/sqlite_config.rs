//! `adapters/sqlite3/sqlite3_adapter_test.rb`, the connection-configuration and read-only rows
//! (unit XE, D2400): `database.yml` keys are typed `ConnectOptions`, a `PRAGMA` read-back is
//! `raw::query`. Ruby-only assertions have no counterpart and are left out where noted: the
//! `StatementInvalid` raised from a `NoMethodError` / `unrecognized pragma parameter :false`
//! (a Ruby `false`/`Symbol` handed to a pragma; the option is a `&str` here, so it cannot be
//! written) and the `NullPool` / `Encoding` object identities.
use loco_orm::raw;
use loco_orm::{ConnectOptions, Db, Error};
use loco_orm_conformance::oracle::check_held;
use loco_orm_conformance::prelude::*;
use serde_json::{json, Value};

fn scratch(tag: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("xe_sqcfg_{tag}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn url(path: &std::path::Path) -> String {
    format!("sqlite://{}", path.display())
}

/// `PRAGMA name` the way Rails' `execute` returns it: `[{name => value}]`.
async fn pragma(db: &Db, name: &str) -> Value {
    let sql = format!("PRAGMA {name}");
    let text = raw::query::<(String,)>(&sql).one().on(db).await.unwrap().0;
    let v = text
        .parse::<i64>()
        .map_or_else(|_| json!(text), |n| json!(n));
    json!([{ name: v }])
}

async fn file_db(tag: &str, f: impl FnOnce(ConnectOptions) -> ConnectOptions) -> Db {
    let d = scratch(tag);
    Db::connect_with(f(ConnectOptions::new(url(&d.join("db.sqlite3")))))
        .await
        .unwrap()
}

#[tokio::test]
async fn adapters__sqlite3__sqlite3_adapter__test_database_should_get_created_when_missing_parent_directories_for_database_path(
) {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let root = scratch("mkdir");
    let path = root.join("a/b/db.sqlite3");
    // `drop_table "ex", if_exists: true` on a database that does not exist yet: Rails returns
    // the table names it was given.
    let db = Db::connect(&url(&path)).await.unwrap();
    raw::execute(r#"DROP TABLE IF EXISTS "ex""#)
        .run()
        .on(&db)
        .await
        .unwrap();
    let gone = raw::query::<(i64,)>("SELECT count(*) FROM sqlite_master WHERE name = 'ex'")
        .one()
        .on(&db)
        .await
        .unwrap()
        .0
        == 0;
    check(
        "L35",
        &loco_orm_conformance::mig::returned(gone, json!(["ex"])),
    );
    check("L39", &path.exists());
}

#[tokio::test]
async fn adapters__sqlite3__sqlite3_adapter__test_database_exists_returns_false_when_the_database_does_not_exist(
) {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let d = scratch("nodb");
    let o = ConnectOptions::new(url(&d.join("missing.sqlite3")));
    check("L43", &o.database_exists().unwrap());
}

#[tokio::test]
async fn adapters__sqlite3__sqlite3_adapter__test_database_exists_returns_true_when_database_exists(
) {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let d = scratch("yesdb");
    let u = url(&d.join("db.sqlite3"));
    let _db = Db::connect(&u).await.unwrap();
    check("L49", &ConnectOptions::new(u).database_exists().unwrap());
}

#[tokio::test]
async fn adapters__sqlite3__sqlite3_adapter__test_connect_with_url() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let d = scratch("url");
    let db = Db::connect(&url(&d.join("db.sqlite3"))).await;
    check_held("L59", &["assert"], db.is_ok());
}

#[tokio::test]
async fn adapters__sqlite3__sqlite3_adapter__test_connect_memory_with_url() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    check_held(
        "L70",
        &["assert"],
        Db::connect("sqlite::memory:").await.is_ok(),
    );
}

#[tokio::test]
async fn adapters__sqlite3__sqlite3_adapter__test_database_exists_returns_true_for_an_in_memory_db()
{
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let _db = Db::connect("sqlite::memory:").await.unwrap();
    check(
        "L77",
        &ConnectOptions::new("sqlite::memory:")
            .database_exists()
            .unwrap(),
    );
}

#[tokio::test]
async fn adapters__sqlite3__sqlite3_adapter__test_nil_timeout() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let db = file_db("nilto", |o| o.lock_timeout(None)).await;
    check_held(
        "L154",
        &["assert"],
        raw::query::<(i64,)>("SELECT 1").one().on(&db).await.is_ok(),
    );
}

#[tokio::test]
async fn adapters__sqlite3__sqlite3_adapter__test_connect() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let db = file_db("conn", |o| o).await;
    check_held(
        "L158",
        &["assert"],
        raw::query::<(i64,)>("SELECT 1").one().on(&db).await.is_ok(),
    );
}

#[tokio::test]
async fn adapters__sqlite3__sqlite3_adapter__test_encoding() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let db = file_db("enc", |o| o).await;
    check(
        "L163",
        &raw::query::<(String,)>("PRAGMA encoding")
            .one()
            .on(&db)
            .await
            .unwrap()
            .0,
    );
}

#[tokio::test]
async fn adapters__sqlite3__sqlite3_adapter__test_default_pragmas() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let db = file_db("defaults", |o| o).await;
    for (line, name) in [
        ("L176", "foreign_keys"),
        ("L177", "journal_mode"),
        ("L178", "synchronous"),
        ("L179", "journal_size_limit"),
        ("L180", "mmap_size"),
        ("L181", "cache_size"),
    ] {
        check(line, &pragma(&db, name).await);
    }
}

#[tokio::test]
async fn adapters__sqlite3__sqlite3_adapter__test_overriding_default_foreign_keys_pragma() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    // `foreign_keys: 0`, `"0"` and `:false`-as-string all end at 0; the last two reach SQLite as text.
    let db = file_db("fk", |o| o.pragma("foreign_keys", "0")).await;
    check("L190", &pragma(&db, "foreign_keys").await);
}

#[tokio::test]
async fn adapters__sqlite3__sqlite3_adapter__test_overriding_default_journal_mode_pragma() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let db = file_db("jm", |o| o.pragma("journal_mode", "delete")).await;
    check("L239", &pragma(&db, "journal_mode").await);
}

#[tokio::test]
async fn adapters__sqlite3__sqlite3_adapter__test_overriding_default_synchronous_pragma() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let db = file_db("sy", |o| o.pragma("synchronous", "2")).await;
    check("L267", &pragma(&db, "synchronous").await);
}

#[tokio::test]
async fn adapters__sqlite3__sqlite3_adapter__test_overriding_default_journal_size_limit_pragma() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let db = file_db("jsl", |o| o.pragma("journal_size_limit", "100")).await;
    check("L290", &pragma(&db, "journal_size_limit").await);
}

#[tokio::test]
async fn adapters__sqlite3__sqlite3_adapter__test_overriding_default_mmap_size_pragma() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let db = file_db("mm", |o| o.pragma("mmap_size", "100")).await;
    check("L338", &pragma(&db, "mmap_size").await);
}

#[tokio::test]
async fn adapters__sqlite3__sqlite3_adapter__test_overriding_default_cache_size_pragma() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let db = file_db("cs", |o| o.pragma("cache_size", "100")).await;
    check("L365", &pragma(&db, "cache_size").await);
}

#[tokio::test]
async fn adapters__sqlite3__sqlite3_adapter__test_setting_new_pragma() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let db = file_db("np", |o| o.pragma("temp_store", "2")).await;
    for (line, name) in [
        ("L400", "foreign_keys"),
        ("L401", "journal_mode"),
        ("L402", "synchronous"),
        ("L403", "journal_size_limit"),
        ("L404", "mmap_size"),
        ("L405", "cache_size"),
        ("L406", "temp_store"),
    ] {
        check(line, &pragma(&db, name).await);
    }
}

#[tokio::test]
async fn adapters__sqlite3__sqlite3_adapter__test_setting_invalid_pragma() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    // Rails warns on stderr and connects without the pragma.
    let o = ConnectOptions::new("sqlite::memory:").pragma("invalid", "1");
    let stderr = o
        .warnings()
        .iter()
        .fold(String::new(), |all, w| all + &format!("{w}\n"));
    let db = Db::connect_with(o).await.unwrap();
    raw::query::<(i64,)>("PRAGMA foreign_keys")
        .one()
        .on(&db)
        .await
        .unwrap();
    check("L425", &stderr);
}

#[tokio::test]
async fn adapters__sqlite3__sqlite3_adapter__test_type_cast_should_not_mutate_encoding() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let db = Db::connect("sqlite::memory:").await.unwrap();
    let (enc,): (String,) = raw::query("PRAGMA encoding").one().on(&db).await.unwrap();
    // `assert_equal Encoding::UTF_8, ..`: Rails records the `Encoding` objects as opaque.
    check_held("L491", &["assert_equal"], enc == "UTF-8");
}

/// A file database with one table, then reopened with `read_only`.
async fn readonly_pair(tag: &str, read_only: Option<bool>) -> Db {
    let d = scratch(tag);
    let u = url(&d.join("ro.sqlite3"));
    let db = Db::connect(&u).await.unwrap();
    raw::execute("CREATE TABLE ar_ro (id INTEGER PRIMARY KEY, name TEXT)")
        .run()
        .on(&db)
        .await
        .unwrap();
    drop(db);
    let o = read_only.map_or_else(
        || ConnectOptions::new(u.clone()),
        |on| ConnectOptions::new(u.clone()).read_only(on),
    );
    Db::connect_with(o).await.unwrap()
}

async fn writable(db: &Db) -> bool {
    raw::execute("INSERT INTO ar_ro(name) VALUES ('x')")
        .run()
        .on(db)
        .await
        .is_ok()
}

#[tokio::test]
async fn adapters__sqlite3__sqlite3_adapter__test_db_is_not_readonly_when_readonly_option_is_false()
{
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    check(
        "L1016",
        &writable(&readonly_pair("rof", Some(false)).await).await,
    );
}

#[tokio::test]
async fn adapters__sqlite3__sqlite3_adapter__test_db_is_not_readonly_when_readonly_option_is_unspecified(
) {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    check("L1026", &writable(&readonly_pair("rou", None).await).await);
}

#[tokio::test]
async fn adapters__sqlite3__sqlite3_adapter__test_db_is_readonly_when_readonly_option_is_true() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    check(
        "L1037",
        &!writable(&readonly_pair("rot", Some(true)).await).await,
    );
}

#[tokio::test]
async fn adapters__sqlite3__sqlite3_adapter__test_writes_are_not_permitted_to_readonly_databases() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let db = readonly_pair("row", Some(true)).await;
    let out = raw::execute("INSERT INTO ar_ro(name) VALUES ('x')")
        .run()
        .on(&db)
        .await;
    check_err("L1048", &out);
}

async fn strict_db(strict: Option<bool>) -> Db {
    let mut o = ConnectOptions::new("sqlite::memory:");
    if let Some(on) = strict {
        o = o.strict_strings(on);
    }
    let db = Db::connect_with(o).await.unwrap();
    raw::execute("CREATE TABLE testings (id INTEGER PRIMARY KEY)")
        .run()
        .on(&db)
        .await
        .unwrap();
    db
}

async fn index_on(db: &Db, col: &str) -> loco_orm::Result<u64> {
    raw::execute(&format!(r#"CREATE INDEX idx_{col} ON testings ("{col}")"#))
        .run()
        .on(db)
        .await
}

#[tokio::test]
async fn adapters__sqlite3__sqlite3_adapter__test_strict_strings_by_default() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let db = strict_db(None).await;
    check(
        "L1059",
        &index_on(&db, "non_existent")
            .await
            .map(|_| Vec::<i64>::new()),
    );
}

#[tokio::test]
async fn adapters__sqlite3__sqlite3_adapter__test_strict_strings_by_default_and_true_in_database_yml(
) {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let db = strict_db(Some(true)).await;
    check_err("L1079", &index_on(&db, "non_existent").await);
}

#[tokio::test]
async fn adapters__sqlite3__sqlite3_adapter__test_strict_strings_by_default_and_false_in_database_yml(
) {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let db = strict_db(Some(false)).await;
    check(
        "L1101",
        &index_on(&db, "non_existent")
            .await
            .map(|_| Vec::<i64>::new()),
    );
}
