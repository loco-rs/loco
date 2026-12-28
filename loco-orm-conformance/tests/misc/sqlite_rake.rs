//! `adapters/sqlite3/sqlite_rake_test.rb` (unit XE, D2400). `DatabaseTasks.create/drop` is
//! `DatabaseTasks::create_reported/drop_reported` (the message Rails prints is its `Display`
//! plus a newline); `structure_dump/load` is `structure::dump/load`. Rails stubs `File.exist?`,
//! `FileUtils.rm` and `Kernel.system`; here the files are real, in a scratch directory, and the
//! assertion on a stubbed call is "the effect the call stood for happened".
use loco_orm::migrate::{DatabaseTasks, DbConfig, TaskMessage};
use loco_orm::structure::{self, IgnoreTable, StructureDump};
use loco_orm::{raw, Db};
use loco_orm_conformance::prelude::*;

fn scratch(tag: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("xe_rake_{tag}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn config(file: &str, root: &std::path::Path) -> DbConfig {
    DbConfig::primary(&format!("sqlite://{file}")).root(root)
}

#[tokio::test]
async fn adapters__sqlite3__sqlite_rake__test_db_checks_database_exists() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let root = scratch("exists");
    let file = root.join("db_create.sqlite3");
    let missing = !file.exists();
    DatabaseTasks::create_reported(&config("db_create.sqlite3", &root))
        .await
        .unwrap();
    let made = missing && file.exists();
    // `File.exist?(database)` is asked: what the task does depends on the answer. A file that is there is reported and
    // left as it is.
    std::fs::write(&file, b"keep").unwrap();
    let again = DatabaseTasks::create_reported(&config("db_create.sqlite3", &root))
        .await
        .unwrap();
    let found = matches!(again, TaskMessage::AlreadyExists(_));
    check(
        "L25",
        &(made && found && std::fs::read(&file).unwrap() == b"keep"),
    );
}

#[tokio::test]
async fn adapters__sqlite3__sqlite_rake__test_when_db_created_successfully_outputs_info_to_stdout()
{
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let root = scratch("created");
    let made = DatabaseTasks::create_reported(&config("db_create.sqlite3", &root))
        .await
        .unwrap();
    check("L35", &format!("{made}\n"));
}

#[tokio::test]
async fn adapters__sqlite3__sqlite_rake__test_db_create_when_file_exists() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let root = scratch("existing");
    std::fs::write(root.join("db_create.sqlite3"), b"keep").unwrap();
    let again = DatabaseTasks::create_reported(&config("db_create.sqlite3", &root))
        .await
        .unwrap();
    check("L43", &format!("{again}\n"));
}

#[tokio::test]
async fn adapters__sqlite3__sqlite_rake__test_db_create_with_file_does_nothing() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let root = scratch("nothing");
    let file = root.join("db_create.sqlite3");
    std::fs::write(&file, b"keep").unwrap();
    DatabaseTasks::create_reported(&config("db_create.sqlite3", &root))
        .await
        .unwrap();
    // `assert_not_called(establish_connection)`. Nothing reports the connections a task makes, so they are not counted.
    // What is checked is that the task did nothing to the file, which is no database, and raised nothing: a task that
    // set the database up would have failed on it or changed it.
    let touched = i64::from(std::fs::read(&file).unwrap() != b"keep");
    check("L49", &touched);
}

#[tokio::test]
async fn adapters__sqlite3__sqlite_rake__test_checks_db_dir_is_absolute() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    // Whether the name is absolute decides which file goes: a relative one is under the root.
    let (root, other) = (scratch("abs"), scratch("abs_other"));
    for dir in [&root, &other] {
        std::fs::write(dir.join("db_create.sqlite3"), b"").unwrap();
    }
    let given = other.join("db_create.sqlite3");
    let absolute = DbConfig::primary(&format!("sqlite://{}", given.display())).root(&root);
    DatabaseTasks::drop_reported(&absolute).await.unwrap();
    let absolute = !given.exists() && root.join("db_create.sqlite3").exists();
    let relative = config("db_create.sqlite3", &root);
    DatabaseTasks::drop_reported(&relative).await.unwrap();
    check(
        "L95",
        &(absolute && !root.join("db_create.sqlite3").exists()),
    );
}

async fn drop_removes(config: &DbConfig, file: &std::path::Path) -> (bool, bool) {
    for suffix in ["", "-shm", "-wal"] {
        std::fs::write(format!("{}{suffix}", file.display()), b"x").unwrap();
    }
    DatabaseTasks::drop_reported(config).await.unwrap();
    let main = !file.exists();
    let side = ["-shm", "-wal"]
        .iter()
        .all(|s| !std::path::Path::new(&format!("{}{s}", file.display())).exists());
    (main, side)
}

#[tokio::test]
async fn adapters__sqlite3__sqlite_rake__test_removes_file_with_absolute_path() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let root = scratch("rmabs");
    let file = root.join("db_create.sqlite3");
    let absolute = DbConfig::primary(&format!("sqlite://{}", file.display())).root("/rails/root");
    let (main, side) = drop_removes(&absolute, &file).await;
    check("L101", &main);
    check("L102", &side);
}

#[tokio::test]
async fn adapters__sqlite3__sqlite_rake__test_generates_absolute_path_with_given_root() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let root = scratch("joined");
    let (joined, beside) = (root.join("db_create.sqlite3"), root.join("other.sqlite3"));
    std::fs::write(&joined, b"").unwrap();
    std::fs::write(&beside, b"").unwrap();
    let config = config("db_create.sqlite3", &root);
    DatabaseTasks::drop_reported(&config).await.unwrap();
    check("L109", &(!joined.exists() && beside.exists()));
}

#[tokio::test]
async fn adapters__sqlite3__sqlite_rake__test_removes_file_with_relative_path() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let root = scratch("rmrel");
    let file = root.join("db_create.sqlite3");
    let (main, side) = drop_removes(&config("db_create.sqlite3", &root), &file).await;
    check("L115", &main);
    check("L116", &side);
}

#[tokio::test]
async fn adapters__sqlite3__sqlite_rake__test_when_db_dropped_successfully_outputs_info_to_stdout()
{
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let root = scratch("dropmsg");
    std::fs::write(root.join("db_create.sqlite3"), b"x").unwrap();
    let dropped = DatabaseTasks::drop_reported(&config("db_create.sqlite3", &root))
        .await
        .unwrap();
    check("L126", &format!("{dropped}\n"));
}

#[tokio::test]
async fn adapters__sqlite3__sqlite_rake__test_db_retrieves_charset() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let file = scratch("charset").join("db_create.sqlite3");
    let cfg = DbConfig::primary(&format!("sqlite://{}", file.display()));
    let db = Db::connect(&cfg.url).await.unwrap();
    let (encoding,): (String,) = raw::query("PRAGMA encoding").one().on(&db).await.unwrap();
    // `assert_called(connection, :encoding)`: the answer is the connection's encoding.
    let charset = DatabaseTasks::charset(&cfg).await.unwrap();
    check("L143", &i64::from(charset == encoding));
}

// `test_db_retrieves_collation` (NoMethodError: SQLite has no `collation`) is not ported: loco-orm
// answers `Ok(None)`, and `NoMethodError` has no entry in `oracle/mappings.toml`.
// `test_db_create_with_error_prints_message` and `test_structure_dump_execution_fails` need the text of
// the swallowed Ruby exception / the `sqlite3` command line, which this implementation does not have.

async fn two_tables(dir: &std::path::Path) -> (String, std::path::PathBuf) {
    let url = format!("sqlite://{}/db_create.sqlite3", dir.display());
    let db = Db::connect(&url).await.unwrap();
    raw::execute("CREATE TABLE bar(id INTEGER)")
        .run()
        .on(&db)
        .await
        .unwrap();
    raw::execute("CREATE TABLE foo(id INTEGER)")
        .run()
        .on(&db)
        .await
        .unwrap();
    db.close().await;
    (url, dir.join("awesome-file.sql"))
}

#[tokio::test]
async fn adapters__sqlite3__sqlite_rake__test_structure_dump() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let dir = scratch("dump");
    let (url, out) = two_tables(&dir).await;
    structure::dump(&url, &out, &StructureDump::default())
        .await
        .unwrap();
    check("L183", &dir.join("db_create.sqlite3").exists());
    check("L184", &out.exists());
    let text = std::fs::read_to_string(&out).unwrap();
    check("L185", &text);
    check("L186", &text);
}

#[tokio::test]
async fn adapters__sqlite3__sqlite_rake__test_structure_dump_with_ignore_tables() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let dir = scratch("dumpignore");
    let (url, out) = two_tables(&dir).await;
    let db = Db::connect(&url).await.unwrap();
    for table in ["prefix_foo", "ignored_foo"] {
        let create = format!("CREATE TABLE {table}(id INTEGER)");
        raw::execute(&create).run().on(&db).await.unwrap();
    }
    db.close().await;
    let options = StructureDump {
        ignore_tables: vec![
            IgnoreTable::Prefix("prefix_".into()),
            IgnoreTable::Named("ignored_foo".into()),
        ],
        ..StructureDump::default()
    };
    structure::dump(&url, &out, &options).await.unwrap();
    check("L200", &dir.join("db_create.sqlite3").exists());
    check("L201", &out.exists());
    let text = std::fs::read_to_string(&out).unwrap();
    check("L203", &text);
    check("L204", &text);
    check("L205", &text);
}

#[tokio::test]
async fn adapters__sqlite3__sqlite_rake__test_structure_load() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let dir = scratch("load");
    let file = dir.join("awesome-file.sql");
    std::fs::write(&file, "select datetime('now', 'localtime');\n").unwrap();
    let url = format!("sqlite://{}/db_create.sqlite3", dir.display());
    structure::load(&url, &file).await.unwrap();
    check("L257", &dir.join("db_create.sqlite3").exists());
}

#[tokio::test]
async fn adapters__sqlite3__sqlite_rake__test_structure_dump_execution_fails() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    // Rails stubs `Kernel.system` to fail; here the database cannot be opened (read-only, no file).
    let url = "sqlite:db_create.sqlite3?mode=ro";
    let file = std::path::Path::new("awesome-file.sql");
    let options = StructureDump {
        extra_flags: vec!["--noop".into()],
        ..StructureDump::default()
    };
    let out = structure::dump(url, file, &options).await;
    let command = structure::dump_command(url, file, &options).unwrap();
    check_err("L220", &out);
    check(
        "L225",
        &out.as_ref().err().map(|e| match e {
            loco_orm::Error::Configuration(m) => m.clone(),
            other => other.to_string(),
        }),
    );
    check(
        "L214",
        &out.as_ref()
            .err()
            .is_some_and(|e| e.to_string().contains(&command)),
    );
}

#[tokio::test]
async fn adapters__sqlite3__sqlite_rake__test_db_create_with_error_prints_message() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    // Rails stubs `establish_connection` to raise; here the database's directory is a file, so it cannot be made.
    let root = scratch("create_error");
    let blocker = root.join("blocker");
    std::fs::write(&blocker, "x").unwrap();
    let out = DatabaseTasks::create_reported(&config("db_create.sqlite3", &blocker)).await;
    check_err("L66", &out);
    let message = out
        .as_ref()
        .err()
        .map(ToString::to_string)
        .unwrap_or_default();
    check_match(
        "L67",
        &message,
        "Couldn't create 'db_create.sqlite3' database. Please check your configuration.",
    );
}

#[tokio::test]
async fn adapters__sqlite3__sqlite_rake__test_db_create_establishes_a_connection() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let root = scratch("create_connects");
    let cfg = config("db_create.sqlite3", &root);
    DatabaseTasks::create_reported(&cfg).await.unwrap();
    // Rails records the configuration `establish_connection` was handed: the adapter and the database. The task keeps no
    // connection here, so what is read is what its own left behind: a SQLite file under the name the configuration gives.
    let made: Vec<_> = std::fs::read_dir(&root)
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    let file = root.join(&made[0]);
    let db = Db::connect(&format!("sqlite://{}", file.display()))
        .await
        .unwrap();
    let adapter = match db.dialect() {
        loco_orm::Dialect::Sqlite => "sqlite3",
        _ => "other",
    };
    let value = serde_json::json!({
        ":adapter": adapter,
        ":database": file.file_name().unwrap().to_string_lossy(),
    });
    check("L61", &vec![value]);
}

#[tokio::test]
async fn adapters__sqlite3__sqlite_rake__test_db_retrieves_collation() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let root = std::env::temp_dir().join(format!("xa_rake_collation_{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    let file = root.join("collation.sqlite3");
    let c = DbConfig::primary(&format!("sqlite://{}?mode=rwc", file.display())).root(&root);
    // SQLite's tasks object has no `collation`: Rails raises `NoMethodError`.
    loco_orm_conformance::oracle::check_held(
        "L160",
        &["assert_raises"],
        matches!(
            DatabaseTasks::adapter_collation(&c).await,
            Err(loco_orm::Error::Unsupported { .. })
        ),
    );
}
