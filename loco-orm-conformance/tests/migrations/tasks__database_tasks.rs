//! `tasks/database_tasks_test.rb`.
//!
//! Rails' `ActiveRecord::Tasks::DatabaseTasks` reads `ENV["VERSION"]`, `ENV["SCOPE"]`,
//! `ENV["VERBOSE"]` and `ENV["SCHEMA"]` and prints; loco-orm's `DatabaseTasks` takes
//! them as arguments and returns what it would print (D129). A Rails `ENV["VERSION"]
//! = "2"` is `MigrateOptions { version: Some("2".into()), .. }`; a stubbed
//! `SchemaDumper.dump` is the real dump of one small table. The schema file is migration
//! source, so Rails' `schema.rb` is `schema.rs`.
use loco_orm::migrate::{
    AdapterTask, DatabaseTasks, DbConfig, DumpOptions, InternalMetadata, MigrateOptions,
    Migrations, SchemaFile, SchemaFormat, TaskFuture,
};
use loco_orm::{ConnectOptions, Db};
use loco_orm_conformance::mig::{Mig, Step};
use loco_orm_conformance::prelude::*;

fn tmp(name: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!("loco-orm-x1-{}-{name}", std::process::id()))
}

#[tokio::test]
async fn tasks__database_tasks__test_unregistered_task() {
    let _cx = Cx::new(&[]).await;
    // `structure_dump` for an adapter nobody registered: a URL scheme loco-orm has no driver for.
    let r = Db::connect_with(ConnectOptions::new("abstract://awesome-file")).await;
    check_err("L300", &r.map(|_| ()));
}

#[tokio::test]
async fn tasks__database_tasks__test_ensure_db_dir() {
    let cx = Cx::new(&[]).await;
    let dir = tmp("ensure_db_dir");
    let _ = std::fs::remove_dir_all(&dir);
    let tasks = DatabaseTasks::new(&dir);
    let config = DbConfig::primary("sqlite::memory:")
        .schema_file(SchemaFile::Named("fake_db_config_schema.rs".to_owned()));
    let path = dir.join("fake_db_config_schema.rs");
    check("L406", &path.is_file());
    tasks
        .dump_schema(
            cx.db(),
            &config,
            SchemaFormat::Source,
            &DumpOptions::new().only(&["authors"]),
        )
        .await
        .unwrap_or_else(|e| panic!("dump_schema: {e}"));
    check("L414", &path.is_file());
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn tasks__database_tasks__test_db_dir_ignored_if_included_in_schema_dump() {
    let cx = Cx::new(&[]).await;
    let dir = tmp("db_dir_included");
    let _ = std::fs::remove_dir_all(&dir);
    let tasks = DatabaseTasks::new(&dir);
    // `schema_dump: "#{dir}/fake_db_config_schema.rb"`: the directory is not added twice.
    let path = dir.join("fake_db_config_schema.rs");
    let config = DbConfig::primary("sqlite::memory:")
        .schema_file(SchemaFile::Named(path.display().to_string()));
    check("L429", &path.is_file());
    tasks
        .dump_schema(
            cx.db(),
            &config,
            SchemaFormat::Source,
            &DumpOptions::new().only(&["authors"]),
        )
        .await
        .unwrap_or_else(|e| panic!("dump_schema: {e}"));
    check("L437", &path.is_file());
    let _ = std::fs::remove_dir_all(&dir);
}

#[allow(
    clippy::literal_string_with_formatting_args,
    reason = "`{dir}` is a literal placeholder replaced by hand, not a format string"
)]
async fn dump_all_count(first: &str, second: &str, dir_name: &str) -> (Cx, usize) {
    let cx = Cx::new(&[]).await;
    let dir = tmp(dir_name);
    let _ = std::fs::remove_dir_all(&dir);
    let tasks = DatabaseTasks::new(&dir);
    let primary =
        DbConfig::primary("sqlite::memory:").schema_file(SchemaFile::Named(first.to_owned()));
    let secondary = DbConfig::named("secondary", "sqlite::memory:").schema_file(SchemaFile::Named(
        second.replace("{dir}", &dir.display().to_string()),
    ));
    let written = tasks
        .dump_all(
            &[(cx.db(), &primary), (cx.db(), &secondary)],
            SchemaFormat::Source,
        )
        .await
        .unwrap_or_else(|e| panic!("dump_all: {e}"));
    let _ = std::fs::remove_dir_all(&dir);
    (cx, written.len())
}

#[tokio::test]
async fn tasks__database_tasks__test_dump_all_only_dumps_same_schema_once() {
    let (_cx, n) = dump_all_count("structure.sql", "structure.sql", "dump_all_once").await;
    check("L465", &n);
}

#[tokio::test]
async fn tasks__database_tasks__test_dump_all_handles_path_normalization_for_deduplication() {
    // `structure.sql` and `db/structure.sql` under the db directory `db`.
    let (_cx, n) = dump_all_count("structure.sql", "{dir}/./structure.sql", "dump_all_norm").await;
    check("L489", &n);
}

#[tokio::test]
async fn tasks__database_tasks__test_warning_for_remote_databases() {
    let _cx = Cx::new(&[]).await;
    let remote = DbConfig::primary("postgres://my.server.tld/my-db");
    let report = DatabaseTasks::create_all(&[remote])
        .await
        .unwrap_or_else(|e| panic!("create_all: {e}"));
    check_match(
        "L533",
        &report.warnings.join("\n"),
        "This task only modifies local databases. my-db is on a remote host.",
    );
}

#[tokio::test]
async fn tasks__database_tasks__test_warning_for_remote_databases_2() {
    let _cx = Cx::new(&[]).await;
    let remote = DbConfig::primary("postgres://my.server.tld/my-db");
    let report = DatabaseTasks::drop_all(&[remote])
        .await
        .unwrap_or_else(|e| panic!("drop_all: {e}"));
    check_match(
        "L839",
        &report.warnings.join("\n"),
        "This task only modifies local databases. my-db is on a remote host.",
    );
}

/// The `valid` migrations folder: three migrations that do nothing but run.
fn valid_migrations() -> Migrations {
    Migrations::new()
        .add(1, "valid_people_have_last_names", Step::new(|_| {}))
        .add(2, "we_need_reminders", Step::new(|_| {}))
        .add(3, "innocent_jointable", Step::new(|_| {}))
}

/// `DatabaseTasksMigrationTestCase`'s database: already migrated to 3.
async fn migrated_db() -> Mig {
    let m = Mig::new().await;
    loco_orm::migrate::Migrator::new(m.db(), valid_migrations())
        .up()
        .await
        .unwrap_or_else(|e| panic!("up: {e}"));
    m
}

fn options(version: &str, verbose: bool) -> MigrateOptions {
    MigrateOptions {
        version: Some(version.to_owned()),
        scope: None,
        verbose,
    }
}

#[tokio::test]
async fn tasks__database_tasks__test_migrate_set_and_unset_empty_values_for_verbose_and_version_env_vars(
) {
    if rails_skipped() {
        return;
    }
    let m = migrated_db().await;
    let tasks = DatabaseTasks::new("db");
    let migrations = valid_migrations();
    // VERSION=2, VERBOSE=false: runs the down migration quietly.
    let out = tasks
        .migrate(m.db(), &migrations, &options("2", false))
        .await;
    check("L1087", &out.map(|o| o.output));
    // VERSION="", VERBOSE="": the latest, verbose (an empty VERBOSE is not "false").
    let out = tasks.migrate(m.db(), &migrations, &options("", true)).await;
    check_match(
        "L1093",
        &out.map(|o| o.output).unwrap_or_default(),
        "migrating",
    );
}

#[tokio::test]
async fn tasks__database_tasks__test_migrate_set_and_unset_nonsense_values_for_verbose_and_version_env_vars(
) {
    if rails_skipped() {
        return;
    }
    let m = migrated_db().await;
    let tasks = DatabaseTasks::new("db");
    let migrations = valid_migrations();
    let out = tasks
        .migrate(m.db(), &migrations, &options("2", false))
        .await;
    check("L1105", &out.map(|o| o.output));
    // VERBOSE="yes" is verbose; version 2 is already the current one: nothing to print.
    let out = tasks
        .migrate(m.db(), &migrations, &options("2", true))
        .await;
    check("L1111", &out.map(|o| o.output));
}

/// The `scope` folder: an unscoped migration and one that only runs under `mysql`.
fn scoped_migrations() -> Migrations {
    Migrations::new()
        .add(1, "unscoped", Step::new(|_| {}))
        .add_scoped(2, "mysql_only", "mysql", Step::new(|_| {}))
}

fn scoped(version: &str, scope: &str, verbose: bool) -> MigrateOptions {
    MigrateOptions {
        version: Some(version.to_owned()),
        scope: Some(scope.to_owned()),
        verbose,
    }
}

async fn migrate_output(m: &Mig, o: &MigrateOptions) -> String {
    DatabaseTasks::new("db")
        .migrate(m.db(), &scoped_migrations(), o)
        .await
        .unwrap_or_else(|e| panic!("migrate: {e}"))
        .output
}

#[tokio::test]
async fn tasks__database_tasks__test_migrate_using_scope_and_verbose_mode() {
    if rails_skipped() {
        return;
    }
    let m = Mig::new().await;
    let o = scoped("2", "mysql", true);
    let out = migrate_output(&m, &o).await;
    check_match("L1131", &out, "migrating");
    check_match("L1132", &out, r"No migrations ran\. \(using mysql scope\)");
    // Migration 2 already ran.
    let out = migrate_output(&m, &o).await;
    check_match("L1136", &out, r"No migrations ran\. \(using mysql scope\)");
    check_match("L1137", &out, "migrating");
}

#[tokio::test]
async fn tasks__database_tasks__test_migrate_using_scope_and_non_verbose_mode() {
    if rails_skipped() {
        return;
    }
    let m = Mig::new().await;
    let o = scoped("2", "mysql", false);
    check("L1150", &migrate_output(&m, &o).await);
    check("L1153", &migrate_output(&m, &o).await);
}

#[tokio::test]
async fn tasks__database_tasks__test_migrate_using_empty_scope_and_verbose_mode() {
    if rails_skipped() {
        return;
    }
    let m = Mig::new().await;
    let o = scoped("2", "", true);
    let out = migrate_output(&m, &o).await;
    check_match("L1167", &out, "migrating");
    check_match("L1168", &out, r"No migrations ran\. \(using mysql scope\)");
    // Migration 1 already ran and 2 is scoped to mysql.
    let out = migrate_output(&m, &o).await;
    check("L1172", &out);
    check_match("L1173", &out, r"No migrations ran\. \(using mysql scope\)");
}

#[tokio::test]
async fn tasks__database_tasks__test_migrate_status_table() {
    if rails_skipped() {
        return;
    }
    // The in-memory database of the Rails run.
    let _cx = Cx::new(&[]).await;
    let db = Db::connect_with(ConnectOptions::new("sqlite::memory:").max_connections(1))
        .await
        .unwrap_or_else(|e| panic!("connect: {e}"));
    let output = DatabaseTasks::migrate_status(&db, &valid_migrations())
        .await
        .unwrap_or_else(|e| panic!("migrate_status: {e}"));
    check_match("L1189", &output, "database: :memory:");
    check_match(
        "L1190",
        &output,
        "down    001             Valid people have last names",
    );
    check_match(
        "L1191",
        &output,
        "down    002             We need reminders",
    );
    check_match(
        "L1192",
        &output,
        "down    003             Innocent jointable",
    );
}

#[tokio::test]
async fn tasks__database_tasks__test_migrate_raise_error_on_invalid_version_format() {
    let cx = Cx::new(&[]).await;
    let tasks = DatabaseTasks::new("db");
    let none = Migrations::new();
    for (version, err_key, match_key) in [
        ("unknown", "L1212", "L1213"),
        ("0.1.11", "L1216", "L1217"),
        ("1.1.11", "L1220", "L1221"),
        ("0 ", "L1224", "L1225"),
        ("1.", "L1228", "L1229"),
        ("1_", "L1232", "L1233"),
        ("1__1", "L1236", "L1237"),
        ("1_name", "L1240", "L1241"),
    ] {
        let r = tasks
            .migrate(cx.db(), &none, &options(version, false))
            .await;
        check_err(err_key, &r);
        let message = r.err().map(|e| e.to_string()).unwrap_or_default();
        check_match(match_key, &message, "Invalid format of target version");
    }
}

#[tokio::test]
async fn tasks__database_tasks__test_truncate_tables() {
    let mut m = Mig::new().await;
    // `Course` and `College` live in Rails' second database; `schema_migrations` has
    // the one applied step.
    m.apply(|s| {
        s.create_table("colleges", |t| {
            t.id();
            t.string("name");
        });
        s.create_table("courses", |t| {
            t.id();
            t.string("name");
        });
    })
    .await
    .unwrap_or_else(|e| panic!("migrate: {e}"));
    for sql in [
        "INSERT INTO colleges (name) VALUES ('Ruby')",
        "INSERT INTO courses (name) VALUES ('A')",
        "INSERT INTO courses (name) VALUES ('B')",
    ] {
        m.execute(sql).await.unwrap_or_else(|e| panic!("{e}"));
    }
    let count = |table: &'static str| {
        let db = m.db().clone();
        async move {
            loco_orm::raw::query::<(i64,)>(&format!("SELECT COUNT(*) FROM {table}"))
                .first()
                .on(&db)
                .await
                .unwrap_or_else(|e| panic!("count: {e}"))
                .map_or(-1, |r| r.0)
        }
    };
    // (`ar_internal_metadata`, L1345 and L1360, has no counterpart: loco-orm keeps
    // no environment record.)
    check("L1344", &count("schema_migrations").await);
    check("L1346", &count("courses").await);
    check("L1347", &count("colleges").await);
    let tables = DatabaseTasks::truncate_all(m.db())
        .await
        .unwrap_or_else(|e| panic!("truncate_all: {e}"));
    let _ = tables;
    check("L1359", &count("schema_migrations").await);
    check("L1361", &count("courses").await);
    check("L1362", &count("colleges").await);
}

#[tokio::test]
async fn tasks__database_tasks__test_target_version_returns_nil_if_version_does_not_exist() {
    let _cx = Cx::new(&[]).await;
    check("L1546", &DatabaseTasks::target_version(None));
}

#[tokio::test]
async fn tasks__database_tasks__test_target_version_returns_nil_if_version_is_empty() {
    let _cx = Cx::new(&[]).await;
    check("L1555", &DatabaseTasks::target_version(Some("")));
}

#[tokio::test]
async fn tasks__database_tasks__test_target_version_returns_converted_to_integer_env_version_if_version_exists(
) {
    let _cx = Cx::new(&[]).await;
    for (key, v) in [
        ("L1564", "0"),
        ("L1567", "42"),
        ("L1570", "042"),
        ("L1573", "2000_01_01_000042"),
    ] {
        check(key, &DatabaseTasks::target_version(Some(v)).unwrap_or(-1));
    }
}

#[tokio::test]
async fn tasks__database_tasks__test_check_target_version_does_not_raise_error_on_empty_version() {
    let _cx = Cx::new(&[]).await;
    check(
        "L1583",
        &DatabaseTasks::check_target_version(Some(""))
            .err()
            .map(|e| e.to_string()),
    );
}

#[tokio::test]
async fn tasks__database_tasks__test_check_target_version_does_not_raise_error_if_version_is_not_set(
) {
    let _cx = Cx::new(&[]).await;
    check(
        "L1590",
        &DatabaseTasks::check_target_version(None)
            .err()
            .map(|e| e.to_string()),
    );
}

#[tokio::test]
async fn tasks__database_tasks__test_check_target_version_raises_error_on_invalid_version_format() {
    let _cx = Cx::new(&[]).await;
    for (version, err_key, match_key) in [
        ("unknown", "L1599", "L1600"),
        ("0.1.11", "L1603", "L1604"),
        ("1.1.11", "L1607", "L1608"),
        ("0 ", "L1611", "L1612"),
        ("1.", "L1615", "L1616"),
        ("1_", "L1619", "L1620"),
        ("1_name", "L1623", "L1624"),
    ] {
        let r = DatabaseTasks::check_target_version(Some(version));
        check_err(err_key, &r);
        let message = r.err().map(|e| e.to_string()).unwrap_or_default();
        check_match(match_key, &message, "Invalid format of target version");
    }
}

#[tokio::test]
async fn tasks__database_tasks__test_check_target_version_does_not_raise_error_on_valid_version_format(
) {
    let _cx = Cx::new(&[]).await;
    for (key, v) in [
        ("L1633", "0"),
        ("L1636", "1"),
        ("L1639", "001"),
        ("L1642", "1_001"),
        ("L1645", "001_name.rb"),
    ] {
        check(
            key,
            &DatabaseTasks::check_target_version(Some(v))
                .err()
                .map(|e| e.to_string()),
        );
    }
}

/// Rails names its schema file `schema.rb`; loco-orm's is migration source, `schema.rs`.
/// The path is written with Rails' extension so the oracle compares the same text.
fn rails_name(path: &str) -> String {
    path.strip_suffix(".rs")
        .map_or_else(|| path.to_owned(), |p| format!("{p}.rb"))
}

#[allow(
    clippy::single_option_map,
    reason = "kept as a named helper so the call sites read like the Rails ones"
)]
fn path_text(p: Option<std::path::PathBuf>) -> Option<String> {
    p.map(|p| p.display().to_string())
}

fn dev(name: &str) -> DbConfig {
    DbConfig::named(name, "sqlite::memory:")
}

#[tokio::test]
async fn tasks__database_tasks__test_check_dump_filename_defaults() {
    let _cx = Cx::new(&[]).await;
    let tasks = DatabaseTasks::new("/tmp");
    let path = path_text(tasks.schema_dump_path(&dev("primary"), SchemaFormat::Source, None));
    check("L1704", &rails_name(&path.unwrap_or_default()));
}

#[tokio::test]
async fn tasks__database_tasks__test_check_dump_filename_with_schema_env() {
    let _cx = Cx::new(&[]).await;
    let tasks = DatabaseTasks::new("/tmp");
    let path = path_text(tasks.schema_dump_path(
        &dev("primary"),
        SchemaFormat::Source,
        Some("schema_path"),
    ));
    check("L1714", &path.unwrap_or_default());
}

#[tokio::test]
async fn tasks__database_tasks__test_check_dump_filename_for_fmt_format() {
    let _cx = Cx::new(&[]).await;
    let tasks = DatabaseTasks::new("/tmp");
    let path = path_text(tasks.schema_dump_path(&dev("primary"), SchemaFormat::Source, None));
    check("L1725", &rails_name(&path.unwrap_or_default()));
}

#[tokio::test]
async fn tasks__database_tasks__test_check_dump_filename_defaults_for_non_primary_databases() {
    let _cx = Cx::new(&[]).await;
    let tasks = DatabaseTasks::new("/tmp");
    let path = path_text(tasks.schema_dump_path(&dev("secondary"), SchemaFormat::Source, None));
    check("L1740", &rails_name(&path.unwrap_or_default()));
}

#[tokio::test]
async fn tasks__database_tasks__test_setting_schema_dump_to_nil() {
    let _cx = Cx::new(&[]).await;
    let tasks = DatabaseTasks::new("/tmp");
    let config = dev("primary").schema_file(SchemaFile::Disabled);
    check(
        "L1751",
        &path_text(tasks.schema_dump_path(&config, SchemaFormat::Source, None)),
    );
}

#[tokio::test]
async fn tasks__database_tasks__test_check_dump_filename_with_schema_env_with_non_primary_databases(
) {
    let _cx = Cx::new(&[]).await;
    let tasks = DatabaseTasks::new("/tmp");
    let path = path_text(tasks.schema_dump_path(
        &dev("secondary"),
        SchemaFormat::Source,
        Some("schema_path"),
    ));
    check("L1767", &path.unwrap_or_default());
}

#[tokio::test]
async fn tasks__database_tasks__test_check_dump_filename_for_fmt_format_with_non_primary_databases()
{
    let _cx = Cx::new(&[]).await;
    let tasks = DatabaseTasks::new("/tmp");
    let path = path_text(tasks.schema_dump_path(&dev("secondary"), SchemaFormat::Source, None));
    check("L1784", &rails_name(&path.unwrap_or_default()));
}

// ---- protected environments (D229) -----------------------------------------------------

/// The scratch database holds one migration and `ar_internal_metadata` with `environment` set
/// to `default_env`, the environment the Rails run recorded.
async fn stored_environment_db() -> Mig {
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table("people", |t| {
            t.id();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("apply: {e}"));
    let metadata = InternalMetadata::new();
    metadata
        .create_table(m.db())
        .await
        .unwrap_or_else(|e| panic!("create_table: {e}"));
    metadata
        .set(m.db(), "environment", "default_env")
        .await
        .unwrap_or_else(|e| panic!("set: {e}"));
    m
}

#[tokio::test]
async fn tasks__database_tasks__test_raises_an_error_when_called_with_protected_environment() {
    if rails_skipped() {
        return;
    }
    let m = stored_environment_db().await;
    let tasks = DatabaseTasks::new(tmp("protected_environment"));
    check("L109", &tasks.protected_environment_names().to_vec());
    // Not protected: no error.
    tasks
        .check_protected_environments(m.db(), "default_env")
        .await
        .unwrap_or_else(|e| panic!("check_protected_environments: {e}"));
    let tasks = tasks.protected_environments(&["default_env"]);
    check_err(
        "L115",
        &tasks
            .check_protected_environments(m.db(), "default_env")
            .await,
    );
}

/// Rails' `[current_env.to_sym]`: a symbol and a string name the same environment.
#[tokio::test]
async fn tasks__database_tasks__test_raises_an_error_when_called_with_protected_environment_which_name_is_a_symbol(
) {
    if rails_skipped() {
        return;
    }
    let m = stored_environment_db().await;
    let tasks = DatabaseTasks::new(tmp("protected_environment_symbol"));
    check("L135", &tasks.protected_environment_names().to_vec());
    tasks
        .check_protected_environments(m.db(), "default_env")
        .await
        .unwrap_or_else(|e| panic!("check_protected_environments: {e}"));
    let tasks = tasks.protected_environments(&["default_env"]);
    check_err(
        "L140",
        &tasks
            .check_protected_environments(m.db(), "default_env")
            .await,
    );
}

/// `check_protected_environments!(env)` over every configured database: the first one that
/// refuses is the error.
async fn check_all_protected(
    tasks: &DatabaseTasks,
    databases: &[&Mig],
    env: &str,
) -> loco_orm::Result<()> {
    for m in databases {
        tasks.check_protected_environments(m.db(), env).await?;
    }
    Ok(())
}

#[tokio::test]
async fn tasks__database_tasks__test_with_multiple_databases() {
    if rails_skipped() {
        return;
    }
    let primary = Mig::new().await;
    let mut secondary = primary.secondary().await;
    // `create_table_and_set_flags(current_env)` on each: the environment each database was
    // last run in.
    let metadata = InternalMetadata::new();
    for m in [&primary, &secondary] {
        metadata
            .create_table(m.db())
            .await
            .unwrap_or_else(|e| panic!("create_table: {e}"));
        metadata
            .set(m.db(), "environment", "default_env")
            .await
            .unwrap_or_else(|e| panic!("set: {e}"));
    }
    let current = metadata
        .get(primary.db(), "environment")
        .await
        .unwrap_or_else(|e| panic!("get: {e}"));
    check("L199", &current);
    let tasks = DatabaseTasks::new(tmp("multiple_databases"));
    check("L207", &tasks.protected_environment_names().to_vec());
    // Not protected: no error from either database (nothing is recorded: `assert not raises`).
    check_all_protected(&tasks, &[&primary, &secondary], "default_env")
        .await
        .unwrap_or_else(|e| panic!("check_protected_environments: {e}"));
    // `schema_migration.create_version("1")` on the secondary, then the environment is protected.
    secondary
        .apply(|s| {
            s.create_table("people", |t| {
                t.id();
            });
        })
        .await
        .unwrap_or_else(|e| panic!("apply: {e}"));
    let tasks = tasks.protected_environments(&["default_env"]);
    check_err(
        "L219",
        &check_all_protected(&tasks, &[&primary, &secondary], "default_env").await,
    );
}

#[tokio::test]
async fn tasks__database_tasks__test_raises_an_error_if_no_migrations_have_been_made() {
    if rails_skipped() {
        return;
    }
    let m = stored_environment_db().await;
    let metadata = InternalMetadata::new();
    check(
        "L155",
        &metadata
            .table_exists(m.db())
            .await
            .unwrap_or_else(|e| panic!("table_exists: {e}")),
    );
    metadata
        .drop_table(m.db())
        .await
        .unwrap_or_else(|e| panic!("drop_table: {e}"));
    check(
        "L157",
        &!metadata
            .table_exists(m.db())
            .await
            .unwrap_or_else(|e| panic!("table_exists: {e}")),
    );
    let tasks = DatabaseTasks::new(tmp("no_migrations"));
    check_err(
        "L159",
        &tasks
            .check_protected_environments(m.db(), "default_env")
            .await,
    );
}

// ---- create_all / drop_all: which configurations the task touches (queue 205, D2515) -------
//
// Rails stubs `DatabaseTasks.create` / `drop` and counts the calls (`assert_called` / `assert_not_called`).
// `create_all` returns the names it created in `done`: that count is the number of calls. The three
// local-host rows ask the predicate `create_all` / `drop_all` use (`DbConfig::is_local`), since a real
// `create` would make a database on the server.

fn dev_url(url: &str) -> DbConfig {
    DbConfig::named("development", url)
}

async fn done_after(create: bool, config: DbConfig) -> usize {
    let report = if create {
        DatabaseTasks::create_all(&[config]).await
    } else {
        DatabaseTasks::drop_all(&[config]).await
    }
    .unwrap_or_else(|e| panic!("task: {e}"));
    report.done.len()
}

fn local_count(host: &str) -> usize {
    let url = if host.is_empty() {
        "postgres:///my-db".to_owned()
    } else {
        format!("postgres://{host}/my-db")
    };
    usize::from(dev_url(&url).is_local())
}

#[tokio::test]
async fn tasks__database_tasks__test_ignores_configurations_without_databases() {
    let _cx = Cx::new(&[]).await;
    check(
        "L511",
        &done_after(true, dev_url("postgres://localhost/")).await,
    );
}

#[tokio::test]
async fn tasks__database_tasks__test_ignores_remote_databases() {
    let _cx = Cx::new(&[]).await;
    check(
        "L521",
        &done_after(true, dev_url("postgres://my.server.tld/my-db")).await,
    );
}

#[tokio::test]
async fn tasks__database_tasks__test_creates_configurations_with_local_ip() {
    let _cx = Cx::new(&[]).await;
    check("L542", &local_count("127.0.0.1"));
}

#[tokio::test]
async fn tasks__database_tasks__test_creates_configurations_with_local_host() {
    let _cx = Cx::new(&[]).await;
    check("L552", &local_count("localhost"));
}

#[tokio::test]
async fn tasks__database_tasks__test_creates_configurations_with_blank_hosts() {
    let _cx = Cx::new(&[]).await;
    check("L562", &local_count(""));
}

#[tokio::test]
async fn tasks__database_tasks__test_ignores_configurations_without_databases_2() {
    let _cx = Cx::new(&[]).await;
    check(
        "L817",
        &done_after(false, dev_url("postgres://localhost/")).await,
    );
}

#[tokio::test]
async fn tasks__database_tasks__test_ignores_remote_databases_2() {
    let _cx = Cx::new(&[]).await;
    check(
        "L827",
        &done_after(false, dev_url("postgres://my.server.tld/my-db")).await,
    );
}

#[tokio::test]
async fn tasks__database_tasks__test_drops_configurations_with_local_ip() {
    let _cx = Cx::new(&[]).await;
    check("L848", &local_count("127.0.0.1"));
}

#[tokio::test]
async fn tasks__database_tasks__test_drops_configurations_with_local_host() {
    let _cx = Cx::new(&[]).await;
    check("L858", &local_count("localhost"));
}

#[tokio::test]
async fn tasks__database_tasks__test_drops_configurations_with_blank_hosts() {
    let _cx = Cx::new(&[]).await;
    check("L868", &local_count(""));
}

/// Rails' mock task class: every call it gets, as `name(arguments)`.
#[derive(Debug, Default, Clone)]
struct Recording(std::sync::Arc<std::sync::Mutex<Vec<String>>>);

impl Recording {
    fn calls(&self) -> Vec<String> {
        self.0.lock().unwrap().clone()
    }
    fn note(&self, call: String) -> TaskFuture<'_, ()> {
        self.0.lock().unwrap().push(call);
        Box::pin(async { Ok(()) })
    }
}

impl AdapterTask for Recording {
    fn create<'a>(&'a self, _: &'a DbConfig) -> TaskFuture<'a, ()> {
        self.note("create".into())
    }
    fn drop_db<'a>(&'a self, _: &'a DbConfig) -> TaskFuture<'a, ()> {
        self.note("drop".into())
    }
    fn purge<'a>(&'a self, _: &'a DbConfig) -> TaskFuture<'a, ()> {
        self.note("purge".into())
    }
    fn charset<'a>(&'a self, _: &'a DbConfig) -> TaskFuture<'a, String> {
        self.0.lock().unwrap().push("charset".into());
        Box::pin(async { Ok("utf8".to_owned()) })
    }
    fn collation<'a>(&'a self, _: &'a DbConfig) -> TaskFuture<'a, Option<String>> {
        self.0.lock().unwrap().push("collation".into());
        Box::pin(async { Ok(None) })
    }
    fn structure_dump<'a>(
        &'a self,
        _: &'a DbConfig,
        filename: &'a str,
        extra: Option<&'a str>,
    ) -> TaskFuture<'a, ()> {
        self.note(format!("structure_dump({filename}, {extra:?})"))
    }
    fn structure_load<'a>(
        &'a self,
        _: &'a DbConfig,
        filename: &'a str,
        extra: Option<&'a str>,
    ) -> TaskFuture<'a, ()> {
        self.note(format!("structure_load({filename}, {extra:?})"))
    }
}

fn recording(pattern: &str) -> (DatabaseTasks, Recording) {
    let mock = Recording::default();
    let task: std::sync::Arc<dyn AdapterTask> = std::sync::Arc::new(mock.clone());
    let tasks = DatabaseTasks::new("db").register_task(pattern, task);
    (tasks, mock)
}

#[tokio::test]
async fn tasks__database_tasks__test_register_task() {
    let _cx = Cx::new(&[]).await;
    let (tasks, mock) = recording("abstract");
    let config = DbConfig::primary("abstract://awesome");
    tasks
        .structure_dump(&config, "awesome-file.sql", None)
        .await
        .unwrap_or_else(|e| panic!("structure_dump: {e}"));
    check(
        "L276",
        &(mock.calls() == ["structure_dump(awesome-file.sql, None)"]),
    );
}

#[tokio::test]
async fn tasks__database_tasks__test_register_task_precedence() {
    let _cx = Cx::new(&[]).await;
    // `custom_mysql` also matches the built-in `mysql` pattern; the later registration wins.
    let (tasks, mock) = recording("custom_mysql");
    let config = DbConfig::primary("custom_mysql://awesome");
    tasks
        .structure_dump(&config, "awesome-file.sql", None)
        .await
        .unwrap_or_else(|e| panic!("structure_dump: {e}"));
    check(
        "L291",
        &(mock.calls() == ["structure_dump(awesome-file.sql, None)"]),
    );
}

/// `ADAPTERS_TASKS.each { |k, v| define_method("test_#{k}_create") .. }`: the task registered
/// for the adapter (`sqlite`) gets the call once.
#[tokio::test]
async fn tasks__database_tasks__test_k_create() {
    let _cx = Cx::new(&[]).await;
    let (tasks, mock) = recording("sqlite");
    tasks
        .create_with(&DbConfig::primary("sqlite://adapter"))
        .await
        .unwrap_or_else(|e| panic!("create: {e}"));
    check(
        "L312",
        &mock.calls().iter().filter(|c| *c == "create").count(),
    );
}

#[tokio::test]
async fn tasks__database_tasks__test_k_drop() {
    let _cx = Cx::new(&[]).await;
    let (tasks, mock) = recording("sqlite");
    tasks
        .drop_with(&DbConfig::primary("sqlite://adapter"))
        .await
        .unwrap_or_else(|e| panic!("drop: {e}"));
    check(
        "L791",
        &mock.calls().iter().filter(|c| *c == "drop").count(),
    );
}

#[tokio::test]
async fn tasks__database_tasks__test_k_purge() {
    let _cx = Cx::new(&[]).await;
    let (tasks, mock) = recording("sqlite");
    tasks
        .purge_with(&DbConfig::primary("sqlite://adapter"))
        .await
        .unwrap_or_else(|e| panic!("purge: {e}"));
    check(
        "L1266",
        &mock.calls().iter().filter(|c| *c == "purge").count(),
    );
}

#[tokio::test]
async fn tasks__database_tasks__test_k_charset() {
    let _cx = Cx::new(&[]).await;
    let (tasks, mock) = recording("sqlite");
    tasks
        .charset_with(&DbConfig::primary("sqlite://adapter"))
        .await
        .unwrap_or_else(|e| panic!("charset: {e}"));
    check(
        "L1483",
        &mock.calls().iter().filter(|c| *c == "charset").count(),
    );
}

#[tokio::test]
async fn tasks__database_tasks__test_k_collation() {
    let _cx = Cx::new(&[]).await;
    let (tasks, mock) = recording("sqlite");
    tasks
        .collation_with(&DbConfig::primary("sqlite://adapter"))
        .await
        .unwrap_or_else(|e| panic!("collation: {e}"));
    check(
        "L1516",
        &mock.calls().iter().filter(|c| *c == "collation").count(),
    );
}

#[tokio::test]
async fn tasks__database_tasks__test_k_structure_dump() {
    let _cx = Cx::new(&[]).await;
    let (tasks, mock) = recording("sqlite");
    tasks
        .structure_dump(
            &DbConfig::primary("sqlite://adapter"),
            "awesome-file.sql",
            None,
        )
        .await
        .unwrap_or_else(|e| panic!("structure_dump: {e}"));
    check(
        "L1657",
        &(mock.calls() == ["structure_dump(awesome-file.sql, None)"]),
    );
}

#[tokio::test]
async fn tasks__database_tasks__test_k_structure_load() {
    let _cx = Cx::new(&[]).await;
    let (tasks, mock) = recording("sqlite");
    tasks
        .structure_load(
            &DbConfig::primary("sqlite://adapter"),
            "awesome-file.sql",
            None,
        )
        .await
        .unwrap_or_else(|e| panic!("structure_load: {e}"));
    check(
        "L1674",
        &(mock.calls() == ["structure_load(awesome-file.sql, None)"]),
    );
}

#[tokio::test]
async fn tasks__database_tasks__test_migrate_raise_error_on_failed_check_target_version() {
    let cx = Cx::new(&[]).await;
    // `DatabaseTasks.stub(:check_target_version, -> { raise "foo" })`.
    let tasks = DatabaseTasks::new("db")
        .version_check(|_| Err(loco_orm::Error::Configuration("foo".to_owned())));
    let r = tasks
        .migrate(cx.db(), &Migrations::new(), &MigrateOptions::default())
        .await;
    check_err("L1248", &r);
    let message = match r {
        Err(loco_orm::Error::Configuration(m)) => m,
        other => panic!("expected the stubbed error, got {other:?}"),
    };
    check("L1249", &message);
}

#[tokio::test]
async fn tasks__database_tasks__test_migrate_clears_schema_cache_afterward() {
    let m = Mig::new().await;
    // `assert_called(schema_cache, :clear!)`: what the pool had read for itself is gone.
    m.db()
        .load_schema_cache(r#"{"indexes":{"zz_probe":[]},"defaults":{"zz_probe":[]}}"#)
        .await
        .unwrap_or_else(|e| panic!("load_schema_cache: {e}"));
    let warm = m
        .db()
        .dump_schema_cache()
        .await
        .unwrap()
        .contains("zz_probe");
    DatabaseTasks::new("db")
        .migrate(m.db(), &Migrations::new(), &MigrateOptions::default())
        .await
        .unwrap_or_else(|e| panic!("migrate: {e}"));
    // Rails counts the `clear!` calls: one, once the warm cache is empty.
    check(
        "L1254",
        &usize::from(
            warm && !m
                .db()
                .dump_schema_cache()
                .await
                .unwrap()
                .contains("zz_probe"),
        ),
    );
}
