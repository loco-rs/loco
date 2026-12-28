//! `adapters/sqlite3/sqlite3_adapter_test.rb`, the connection-configuration and read-only rows
//! (unit XE, D2400): `database.yml` keys are typed `ConnectOptions`, a `PRAGMA` read-back is
//! `raw::query`. A pragma's value is text here, so Ruby's `false`, `0`, `"false"` and `:false` are the
//! texts `"false"` and `"0"`; a value that is refused is `Error::Configuration`, not Rails' `StatementInvalid`.
use loco_orm::migrate::{Change, Migrations, Migrator, Schema};
use loco_orm::raw;
use loco_orm::{ConnectOptions, Db, Error};
use loco_orm_conformance::oracle::{check_held, check_match, unchecked, Dialect as OracleDialect};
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

/// `with_file_connection(pragmas: { name => value }) { |conn| conn.execute("PRAGMA name") }`.
async fn with_pragma(name: &str, value: &str) -> Value {
    let db = file_db(name, |o| o.pragma(name, value)).await;
    pragma(&db, name).await
}

/// The error of a connection whose pragma has a value Rails refuses: `raises` is the line of the `assert_raises`,
/// `matches` that of the `assert_match` on its message.
async fn refuses_pragma(name: &str, value: &str, raises: &str, matches: &str, message: &str) {
    let path = scratch(name).join("db.sqlite3");
    let refused = Db::connect_with(ConnectOptions::new(url(&path)).pragma(name, value))
        .await
        .map(drop);
    check_held(
        raises,
        &["assert_raises"],
        matches!(refused, Err(Error::Configuration(_))),
    );
    check_match(matches, &refused.unwrap_err().to_string(), message);
}

#[tokio::test]
async fn adapters__sqlite3__sqlite3_adapter__test_database_should_get_created_when_missing_parent_directories_for_database_path(
) {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let root = scratch("mkdir");
    let path = root.join("_not_exist/-cinco-dog.sqlite3");
    // `drop_table "ex", if_exists: true` on a database that does not exist yet: Rails returns
    // the table names it was given.
    let db = Db::connect(&url(&path)).await.unwrap();
    migrate(&db, |s| {
        s.drop_table_if_exists("ex");
    })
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
    check(
        "L39",
        &ConnectOptions::new(url(&path)).database_exists().unwrap(),
    );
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
    check("L163", &db.charset().await.unwrap());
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
    // `false`, `0` and `"false"`.
    check("L190", &with_pragma("foreign_keys", "false").await);
    check("L194", &with_pragma("foreign_keys", "0").await);
    check("L198", &with_pragma("foreign_keys", "false").await);
    let why = "a value is text, so Ruby's `:false` is the word `false` that L198 accepts";
    unchecked("L201", &["assert_raises"], why);
    unchecked("L206", &["assert_match"], why);
}

#[tokio::test]
async fn adapters__sqlite3__sqlite3_adapter__test_overriding_default_journal_mode_pragma() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    // `"delete"` and `:delete`, on one file.
    let path = scratch("journal_mode_test").join("journal_mode_test.sqlite3");
    for line in ["L239", "L243"] {
        let o = ConnectOptions::new(url(&path)).pragma("journal_mode", "delete");
        let db = Db::connect_with(o).await.unwrap();
        check(line, &pragma(&db, "journal_mode").await);
        db.close().await;
    }
    for (value, raises, matches) in [("0", "L246", "L251"), ("false", "L253", "L258")] {
        let message = format!("unrecognized journal_mode {value}");
        refuses_pragma("journal_mode", value, raises, matches, &message).await;
    }
}

#[tokio::test]
async fn adapters__sqlite3__sqlite3_adapter__test_overriding_default_synchronous_pragma() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    // `:full`, `2` and `"full"`.
    check("L267", &with_pragma("synchronous", "full").await);
    check("L271", &with_pragma("synchronous", "2").await);
    check("L275", &with_pragma("synchronous", "full").await);
    let message = "unrecognized synchronous false";
    refuses_pragma("synchronous", "false", "L278", "L283", message).await;
}

#[tokio::test]
async fn adapters__sqlite3__sqlite3_adapter__test_overriding_default_journal_size_limit_pragma() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    // `100` and `"200"`.
    check("L290", &with_pragma("journal_size_limit", "100").await);
    check("L294", &with_pragma("journal_size_limit", "200").await);
    // `false` and `:false`: Ruby's message is that they have no `to_i`.
    let message = "pragma journal_size_limit takes an integer, not `false`";
    refuses_pragma("journal_size_limit", "false", "L297", "L302", message).await;
    refuses_pragma("journal_size_limit", "false", "L304", "L309", message).await;
}

#[tokio::test]
async fn adapters__sqlite3__sqlite3_adapter__test_overriding_default_mmap_size_pragma() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    // `100` and `"200"`.
    check("L338", &with_pragma("mmap_size", "100").await);
    check("L342", &with_pragma("mmap_size", "200").await);
    // `false` and `:false`: Ruby's message is that they have no `to_i`.
    let message = "pragma mmap_size takes an integer, not `false`";
    refuses_pragma("mmap_size", "false", "L345", "L350", message).await;
    refuses_pragma("mmap_size", "false", "L352", "L357", message).await;
}

#[tokio::test]
async fn adapters__sqlite3__sqlite3_adapter__test_overriding_default_cache_size_pragma() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    // `100` and `"200"`.
    check("L365", &with_pragma("cache_size", "100").await);
    check("L369", &with_pragma("cache_size", "200").await);
    // `false` and `:false`: Ruby's message is that they have no `to_i`.
    let message = "pragma cache_size takes an integer, not `false`";
    refuses_pragma("cache_size", "false", "L372", "L377", message).await;
    refuses_pragma("cache_size", "false", "L379", "L384", message).await;
}

#[tokio::test]
async fn adapters__sqlite3__sqlite3_adapter__test_setting_new_pragma() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let db = file_db("np", |o| o.pragma("temp_store", "memory")).await;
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
    // The warnings loco-orm logged while it connected, one per line.
    let (guard, lines) =
        super::instrumentation::logged_to("loco_orm::driver::sqlite", tracing::Level::WARN);
    let db = Db::connect_with(o).await.unwrap();
    drop(guard);
    let stderr = lines
        .lock()
        .unwrap()
        .iter()
        .fold(String::new(), |all, (_, line)| all + &format!("{line}\n"));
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
    let cx = Cx::new(&[]).await;
    // `name = "hello"`, `Owner.create(name: name)`: the name in hand is what it was, and the stored one is its text.
    let name = "hello".to_owned();
    let owner = loco_orm_conformance::schema::o::Owner::new()
        .set(
            loco_orm_conformance::schema::o::Owner::name,
            Some(name.clone()),
        )
        .create()
        .on(cx.db())
        .await
        .unwrap();
    check_held(
        "L491",
        &["assert_equal"],
        name.as_bytes() == b"hello" && owner.name.as_ref() == Some(&name),
    );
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

/// `raw_connection.readonly?`, asked with a write: SQLite takes it, or refuses it as a write to a read-only database.
/// Any other failure is no answer.
async fn readonly(db: &Db) -> bool {
    let wrote = raw::execute("INSERT INTO ar_ro(name) VALUES ('x')")
        .run()
        .on(db)
        .await;
    match wrote {
        Ok(_) => false,
        Err(e)
            if e.to_string()
                .contains("attempt to write a readonly database") =>
        {
            true
        }
        Err(e) => panic!("the write failed for another reason: {e}"),
    }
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
        &!readonly(&readonly_pair("rof", Some(false)).await).await,
    );
}

#[tokio::test]
async fn adapters__sqlite3__sqlite3_adapter__test_db_is_not_readonly_when_readonly_option_is_unspecified(
) {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    check("L1026", &!readonly(&readonly_pair("rou", None).await).await);
}

#[tokio::test]
async fn adapters__sqlite3__sqlite3_adapter__test_db_is_readonly_when_readonly_option_is_true() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    check(
        "L1037",
        &readonly(&readonly_pair("rot", Some(true)).await).await,
    );
}

#[tokio::test]
async fn adapters__sqlite3__sqlite3_adapter__test_writes_are_not_permitted_to_readonly_databases() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let db = readonly_pair("row", Some(true)).await;
    let out = raw::execute("CREATE TABLE test(id integer)")
        .run()
        .on(&db)
        .await;
    check_err("L1048", &out);
    let error = out.unwrap_err();
    check_match(
        "L1051",
        &error.to_string(),
        "attempt to write a readonly database",
    );
    in_pool_of("L1052", &error, &db);
}

/// `create_table :testings` on a new in-memory database.
async fn strict_db(strict: Option<bool>) -> Db {
    let mut o = ConnectOptions::new("sqlite::memory:");
    if let Some(on) = strict {
        o = o.strict_strings(on);
    }
    let db = Db::connect_with(o).await.unwrap();
    migrate(&db, |s| {
        s.create_table("testings", |t| {
            t.id();
        });
    })
    .await
    .unwrap();
    db
}

struct Step(fn(&mut Schema));

impl Change for Step {
    fn change(&self, s: &mut Schema) {
        (self.0)(s);
    }
}

/// One call of the connection's schema statements.
async fn migrate(db: &Db, step: fn(&mut Schema)) -> loco_orm::Result<()> {
    static VERSION: std::sync::atomic::AtomicI64 = std::sync::atomic::AtomicI64::new(1);
    let version = VERSION.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    Migrator::new(db, Migrations::new().add(version, "step", Step(step)))
        .up()
        .await
        .map(drop)
}

/// `assert_equal conn.pool, error.connection_pool`.
#[track_caller]
fn in_pool_of(key: &str, error: &Error, db: &Db) {
    let pool = db.pool_id(loco_orm::Role::Writing);
    check_held(
        key,
        &["assert_equal"],
        error.connection_pool() == Some(pool),
    );
}

/// `with_strict_strings_by_default { .. }`.
async fn with_strict_strings_by_default<T>(body: impl std::future::Future<Output = T>) -> T {
    loco_orm::set_strict_strings_by_default(true);
    let out = body.await;
    loco_orm::set_strict_strings_by_default(false);
    out
}

fn non_existent(s: &mut Schema) {
    s.add_index("testings", "non_existent");
}

fn non_existent2(s: &mut Schema) {
    s.add_index("testings", "non_existent2");
}

/// `add_index` on a missing column of a strict database: the error, its message and its pool.
async fn refuses_index(db: &Db, step: fn(&mut Schema), column: &str, keys: [&str; 3]) {
    let refused = migrate(db, step).await;
    check_err(keys[0], &refused);
    let error = refused.unwrap_err();
    check_match(
        keys[1],
        &error.to_string(),
        &format!(r#"no such column: "?{column}"?"#),
    );
    in_pool_of(keys[2], &error, db);
}

#[tokio::test]
async fn adapters__sqlite3__sqlite3_adapter__test_strict_strings_by_default() {
    if rails_skipped() {
        return;
    }
    // The error of a statement a migration sends names no pool (L1071, L1083, L1093).
    let _cx = Cx::new(&[]).await;
    let db = strict_db(None).await;
    let added = migrate(&db, non_existent).await;
    check("L1059", &added.map(|()| Vec::<i64>::new()));
    let db = with_strict_strings_by_default(strict_db(None)).await;
    let keys = ["L1067", "L1070", "L1071"];
    refuses_index(&db, non_existent2, "non_existent2", keys).await;
}

#[tokio::test]
async fn adapters__sqlite3__sqlite3_adapter__test_strict_strings_by_default_and_true_in_database_yml(
) {
    if rails_skipped() {
        return;
    }
    // The error of a statement a migration sends names no pool (L1071, L1083, L1093).
    let _cx = Cx::new(&[]).await;
    let db = strict_db(Some(true)).await;
    let keys = ["L1079", "L1082", "L1083"];
    refuses_index(&db, non_existent, "non_existent", keys).await;
    let db = with_strict_strings_by_default(strict_db(Some(true))).await;
    let keys = ["L1089", "L1092", "L1093"];
    refuses_index(&db, non_existent2, "non_existent2", keys).await;
}

#[tokio::test]
async fn adapters__sqlite3__sqlite3_adapter__test_strict_strings_by_default_and_false_in_database_yml(
) {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let db = strict_db(Some(false)).await;
    let added = migrate(&db, non_existent).await;
    check("L1101", &added.map(|()| Vec::<i64>::new()));
    let db = with_strict_strings_by_default(strict_db(Some(false))).await;
    let added = migrate(&db, non_existent).await;
    check("L1109", &added.map(|()| Vec::<i64>::new()));
}
