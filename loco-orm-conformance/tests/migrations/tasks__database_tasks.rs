//! `tasks/database_tasks_test.rb`.
//!
//! Rails' `ActiveRecord::Tasks::DatabaseTasks` reads `ENV["VERSION"]`, `ENV["SCOPE"]`,
//! `ENV["VERBOSE"]` and `ENV["SCHEMA"]` and prints; loco-orm's `DatabaseTasks` takes
//! them as arguments and returns what it would print (D129). A Rails `ENV["VERSION"]
//! = "2"` is `MigrateOptions { version: Some("2".into()), .. }`; a stubbed
//! `SchemaDumper.dump` is the real dump of one small table. The schema file is migration
//! source, so Rails' `schema.rb` is `schema.rs`.
use loco_orm::migrate::{
    AdapterTask, DatabaseTasks, DbConfig, DumpOptions, EnvConfigs, InternalMetadata,
    MigrateOptions, Migrations, SchemaFile, SchemaFormat, SchemaMigration, TaskFuture,
};
use loco_orm::reflect::Reflect;
use loco_orm::{ConnectOptions, Db, Error};
use loco_orm_conformance::db::Cluster;
use loco_orm_conformance::mig::{Mig, Step};
use loco_orm_conformance::oracle::{
    known_gap, rails_skipped, unchecked, use_class, use_test, Dialect,
};
use loco_orm_conformance::prelude::*;

fn tmp(name: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!("loco-orm-x1-{}-{name}", std::process::id()))
}

#[tokio::test]
async fn tasks__database_tasks__test_unregistered_task() {
    let _cx = Cx::new(&[]).await;
    // An adapter nobody registered, and none of the built-in ones.
    let r = DatabaseTasks::new("db")
        .structure_dump(
            &DbConfig::primary("abstract://awesome"),
            "awesome-file.sql",
            None,
        )
        .await;
    check_err("L300", &r);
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

#[model(table_name = "courses")]
struct Course {
    id: Id<Course>,
    name: String,
}

#[model(table_name = "colleges")]
struct College {
    id: Id<College>,
    name: String,
}

#[tokio::test]
async fn tasks__database_tasks__test_truncate_tables() {
    for (class, prefix, suffix) in [
        ("DatabaseTasksTruncateAllTest", "", ""),
        ("DatabaseTasksTruncateAllWithPrefixTest", "p_", ""),
        ("DatabaseTasksTruncateAllWithSuffixTest", "", "_s"),
    ] {
        let m = Mig::new().await;
        if !(prefix.is_empty() && suffix.is_empty()) {
            use_class(class);
        }
        // `Course` and `College` live in Rails' second database, and its name affixes aren't theirs.
        for sql in [
            "CREATE TABLE colleges (id integer PRIMARY KEY, name text NOT NULL)",
            "CREATE TABLE courses (id integer PRIMARY KEY, name text NOT NULL)",
            "INSERT INTO colleges (id, name) VALUES (1, 'Ruby')",
            "INSERT INTO courses (id, name) VALUES (1, 'A'), (2, 'B')",
        ] {
            m.execute(sql).await.unwrap_or_else(|e| panic!("{e}"));
        }
        // Rails stores one row in each, named after its table.
        let ledger = SchemaMigration::new().named_with(prefix, suffix);
        ledger
            .create_table(m.db())
            .await
            .unwrap_or_else(|e| panic!("create_table: {e}"));
        ledger
            .create_version(m.db(), ledger.name())
            .await
            .unwrap_or_else(|e| panic!("create_version: {e}"));
        let metadata = InternalMetadata::new().named_with(prefix, suffix);
        metadata
            .create_table(m.db())
            .await
            .unwrap_or_else(|e| panic!("create_table: {e}"));
        metadata
            .set(m.db(), metadata.name(), "")
            .await
            .unwrap_or_else(|e| panic!("set: {e}"));
        let versions = async || {
            let versions = ledger.versions(m.db()).await;
            versions.unwrap_or_else(|e| panic!("versions: {e}")).len()
        };
        let entries = async || {
            let entry = metadata.get(m.db(), metadata.name()).await;
            usize::from(entry.unwrap_or_else(|e| panic!("get: {e}")).is_some())
        };
        let courses = async || {
            let count = Course::query().count().on(m.db()).await;
            count.unwrap_or_else(|e| panic!("Course.count: {e}"))
        };
        let colleges = async || {
            let count = College::query().count().on(m.db()).await;
            count.unwrap_or_else(|e| panic!("College.count: {e}"))
        };
        check("L1344", &versions().await);
        check("L1345", &entries().await);
        check("L1346", &courses().await);
        check("L1347", &colleges().await);
        // `truncate_all("development")` with the database as the one of that environment.
        let config = DbConfig::primary(m.url())
            .ledger_table(ledger.name())
            .internal_metadata_table(metadata.name());
        let configs = EnvConfigs::new().env("development", vec![config]);
        DatabaseTasks::truncate_current(&configs, "development")
            .await
            .unwrap_or_else(|e| panic!("truncate_all: {e}"));
        check("L1359", &versions().await);
        check("L1360", &entries().await);
        check("L1361", &courses().await);
        check("L1362", &colleges().await);
    }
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
    use_test("test_check_dump_filename_for_sql_format");
    let path = path_text(tasks.schema_dump_path(&dev("primary"), SchemaFormat::Sql, None));
    check("L1725", &path.unwrap_or_default());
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
    use_test("test_check_dump_filename_for_sql_format_with_non_primary_databases");
    let path = path_text(tasks.schema_dump_path(&dev("secondary"), SchemaFormat::Sql, None));
    check("L1784", &path.unwrap_or_default());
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
    unchecked(
        "L103",
        &["assert_equal"],
        "how many times Rails' own code calls `MigrationContext#current_version`, a method the test stubs",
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
    unchecked(
        "L129",
        &["assert_equal"],
        "how many times Rails' own code calls `MigrationContext#current_version`, a method the test stubs",
    );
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
    let configs = EnvConfigs::new().env(
        "default_env",
        vec![
            DbConfig::primary(primary.url()),
            DbConfig::named("secondary", secondary.url()),
        ],
    );
    tasks
        .check_protected_databases(&configs, "default_env")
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
    // The primary has no migrations and lets the task through, so it is the secondary that refuses.
    tasks
        .check_protected_environments(primary.db(), "default_env")
        .await
        .unwrap_or_else(|e| panic!("check_protected_environments: {e}"));
    check_err(
        "L219",
        &tasks
            .check_protected_databases(&configs, "default_env")
            .await,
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
// local-host rows name a port where no server answers, so that no database is made on a real one.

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

/// How many databases the task ran for, on a server that isn't there: port 1 refuses the connection, so a task
/// that ran is that error, and one that left the database alone is a report without it.
async fn tried(create: bool, url: &str) -> usize {
    let all = [dev_url(url)];
    let result = if create {
        DatabaseTasks::create_all(&all).await
    } else {
        DatabaseTasks::drop_all(&all).await
    };
    match result {
        Ok(report) => report.done.len(),
        Err(Error::ConnectionNotEstablished(_)) => 1,
        Err(e) => panic!("task: {e:?}"),
    }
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
    check("L542", &tried(true, "postgres://127.0.0.1:1/my-db").await);
}

#[tokio::test]
async fn tasks__database_tasks__test_creates_configurations_with_local_host() {
    let _cx = Cx::new(&[]).await;
    check("L552", &tried(true, "postgres://localhost:1/my-db").await);
}

#[tokio::test]
async fn tasks__database_tasks__test_creates_configurations_with_blank_hosts() {
    let _cx = Cx::new(&[]).await;
    check("L562", &tried(true, "postgres:///my-db?port=1").await);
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
    check("L848", &tried(false, "postgres://127.0.0.1:1/my-db").await);
}

#[tokio::test]
async fn tasks__database_tasks__test_drops_configurations_with_local_host() {
    let _cx = Cx::new(&[]).await;
    check("L858", &tried(false, "postgres://localhost:1/my-db").await);
}

#[tokio::test]
async fn tasks__database_tasks__test_drops_configurations_with_blank_hosts() {
    let _cx = Cx::new(&[]).await;
    check("L868", &tried(false, "postgres:///my-db?port=1").await);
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
    // `custom_sqlite` also matches the built-in SQLite task (Rails' `custom_mysql` matches the built-in
    // `/mysql/`): the registered one wins. So does the later of two.
    let (tasks, earlier) = recording("custom");
    let later = Recording::default();
    let tasks = tasks.register_task("custom_sqlite", std::sync::Arc::new(later.clone()));
    let config = DbConfig::primary("custom_sqlite://awesome");
    tasks
        .structure_dump(&config, "awesome-file.sql", None)
        .await
        .unwrap_or_else(|e| panic!("structure_dump: {e}"));
    check(
        "L291",
        &(earlier.calls().is_empty()
            && later.calls() == ["structure_dump(awesome-file.sql, None)"]),
    );
}

/// The `ADAPTERS_TASKS` loco-orm has, each with Rails' name of it: `mysql2` and `trilogy` are MySQL (D61).
const SCHEMES: [(&str, &str); 2] = [("sqlite", "sqlite3"), ("postgres", "postgresql")];

/// Tasks with a mock for each scheme: the one for `scheme`, and the other, which must get no call.
fn recording_for(scheme: &str) -> (DatabaseTasks, Recording, Recording) {
    let other = if scheme == "sqlite" {
        "postgres"
    } else {
        "sqlite"
    };
    let (tasks, mock) = recording(scheme);
    let unused = Recording::default();
    let tasks = tasks.register_task(other, std::sync::Arc::new(unused.clone()));
    (tasks, mock, unused)
}

/// How often `mock` got `call`, or nothing when the task of the other adapter got any.
fn only(mock: &Recording, other: &Recording, call: &str) -> Option<usize> {
    let calls = mock.calls().iter().filter(|c| *c == call).count();
    other.calls().is_empty().then_some(calls)
}

/// `DatabaseTasks` with nothing registered, on a database of this run's adapter that does not exist
/// yet. Rails puts its mock in the place of the built-in task's class; a built-in task here has no
/// such seam, so what is seen is what it did.
struct BuiltIn {
    tasks: DatabaseTasks,
    config: DbConfig,
    file: String,
}

impl BuiltIn {
    /// `None` unless `scheme` is this run's.
    async fn new(cx: &Cx, scheme: &str) -> Option<Self> {
        let name = format!("loco_orm_builtin_{}", std::process::id());
        let url = match cx.dialect() {
            Dialect::Sqlite => {
                format!("sqlite://{}.db", std::env::temp_dir().join(&name).display())
            }
            Dialect::Postgres => {
                let server = Cluster::Main.url();
                let (server, _) = server.rsplit_once('/').unwrap_or_default();
                format!("{server}/{name}")
            }
        };
        if !url.starts_with(scheme) {
            return None;
        }
        let built_in = Self {
            tasks: DatabaseTasks::new("db"),
            config: DbConfig::primary(&url),
            file: tmp("structure.sql").display().to_string(),
        };
        let _ = built_in.tasks.drop_with(&built_in.config).await;
        Some(built_in)
    }

    async fn create(&self) {
        let created = self.tasks.create_with(&self.config).await;
        created.unwrap_or_else(|e| panic!("create: {e}"));
    }

    async fn drop(&self) {
        let dropped = self.tasks.drop_with(&self.config).await;
        dropped.unwrap_or_else(|e| panic!("drop: {e}"));
        let _ = std::fs::remove_file(&self.file);
    }

    /// Make the table `kept`.
    async fn fill(&self) {
        let db = self.open().await.unwrap_or_else(|e| panic!("connect: {e}"));
        let made = loco_orm::raw::execute("CREATE TABLE kept (id INTEGER PRIMARY KEY)");
        made.run()
            .on(&db)
            .await
            .unwrap_or_else(|e| panic!("create table: {e}"));
        db.close().await;
    }

    async fn open(&self) -> loco_orm::Result<Db> {
        Db::connect_with(ConnectOptions::new(self.config.url.clone()).max_connections(1)).await
    }

    /// Whether the table `kept` is there; `None` without a database.
    async fn kept(&self) -> Option<bool> {
        // Opening a SQLite file that is not there makes it.
        if self.config.sqlite_path().is_some_and(|path| !path.exists()) {
            return None;
        }
        let db = self.open().await.ok()?;
        let kept = db.schema().table_exists("kept").await;
        db.close().await;
        Some(kept.unwrap_or_else(|e| panic!("table_exists: {e}")))
    }
}

/// `ADAPTERS_TASKS.each { |k, v| define_method("test_#{k}_create") .. }`: the task registered
/// for the adapter gets the call once, and with none registered the built-in one does it.
#[tokio::test]
async fn tasks__database_tasks__test_k_create() {
    let cx = Cx::new(&[]).await;
    for (scheme, rails) in SCHEMES {
        use_test(&format!("test_{rails}_create"));
        let (tasks, mock, other) = recording_for(scheme);
        tasks
            .create_with(&DbConfig::primary(&format!("{scheme}://adapter")))
            .await
            .unwrap_or_else(|e| panic!("create: {e}"));
        check("L312", &only(&mock, &other, "create"));
        if let Some(built_in) = BuiltIn::new(&cx, scheme).await {
            built_in.create().await;
            let done = built_in.kept().await == Some(false);
            built_in.drop().await;
            check_held("L312#0", &["assert_equal"], done);
        }
    }
}

#[tokio::test]
async fn tasks__database_tasks__test_k_drop() {
    let cx = Cx::new(&[]).await;
    for (scheme, rails) in SCHEMES {
        use_test(&format!("test_{rails}_drop"));
        let (tasks, mock, other) = recording_for(scheme);
        tasks
            .drop_with(&DbConfig::primary(&format!("{scheme}://adapter")))
            .await
            .unwrap_or_else(|e| panic!("drop: {e}"));
        check("L791", &only(&mock, &other, "drop"));
        if let Some(built_in) = BuiltIn::new(&cx, scheme).await {
            built_in.create().await;
            let there = built_in.kept().await == Some(false);
            built_in.drop().await;
            let done = there && built_in.kept().await.is_none();
            check_held("L791#0", &["assert_equal"], done);
        }
    }
}

#[tokio::test]
async fn tasks__database_tasks__test_k_purge() {
    let cx = Cx::new(&[]).await;
    for (scheme, rails) in SCHEMES {
        use_test(&format!("test_{rails}_purge"));
        let (tasks, mock, other) = recording_for(scheme);
        tasks
            .purge_with(&DbConfig::primary(&format!("{scheme}://adapter")))
            .await
            .unwrap_or_else(|e| panic!("purge: {e}"));
        check("L1266", &only(&mock, &other, "purge"));
        if let Some(built_in) = BuiltIn::new(&cx, scheme).await {
            built_in.create().await;
            built_in.fill().await;
            let filled = built_in.kept().await == Some(true);
            let purged = built_in.tasks.purge_with(&built_in.config).await;
            purged.unwrap_or_else(|e| panic!("purge: {e}"));
            let done = filled && built_in.kept().await == Some(false);
            built_in.drop().await;
            check_held("L1266#0", &["assert_equal"], done);
        }
    }
}

#[tokio::test]
async fn tasks__database_tasks__test_k_charset() {
    let cx = Cx::new(&[]).await;
    for (scheme, rails) in SCHEMES {
        use_test(&format!("test_{rails}_charset"));
        let (tasks, mock, other) = recording_for(scheme);
        tasks
            .charset_with(&DbConfig::primary(&format!("{scheme}://adapter")))
            .await
            .unwrap_or_else(|e| panic!("charset: {e}"));
        check("L1483", &only(&mock, &other, "charset"));
        if let Some(built_in) = BuiltIn::new(&cx, scheme).await {
            built_in.create().await;
            let charset = built_in.tasks.charset_with(&built_in.config).await;
            let charset = charset.unwrap_or_else(|e| panic!("charset: {e}"));
            let done = ["UTF-8", "UTF8"].contains(&charset.as_str());
            built_in.drop().await;
            check_held("L1483#0", &["assert_equal"], done);
        }
    }
}

#[tokio::test]
async fn tasks__database_tasks__test_k_collation() {
    let cx = Cx::new(&[]).await;
    for (scheme, rails) in SCHEMES {
        use_test(&format!("test_{rails}_collation"));
        let (tasks, mock, other) = recording_for(scheme);
        tasks
            .collation_with(&DbConfig::primary(&format!("{scheme}://adapter")))
            .await
            .unwrap_or_else(|e| panic!("collation: {e}"));
        check("L1516", &only(&mock, &other, "collation"));
        if let Some(built_in) = BuiltIn::new(&cx, scheme).await {
            built_in.create().await;
            let collation = built_in.tasks.collation_with(&built_in.config).await;
            let collation = collation.unwrap_or_else(|e| panic!("collation: {e}"));
            // SQLite has none for a whole database.
            let done = collation.is_some() == (cx.dialect() == Dialect::Postgres);
            built_in.drop().await;
            check_held("L1516#0", &["assert_equal"], done);
        }
    }
}

#[tokio::test]
async fn tasks__database_tasks__test_k_structure_dump() {
    let cx = Cx::new(&[]).await;
    for (scheme, rails) in SCHEMES {
        use_test(&format!("test_{rails}_structure_dump"));
        let (tasks, mock, other) = recording_for(scheme);
        tasks
            .structure_dump(
                &DbConfig::primary(&format!("{scheme}://adapter")),
                "awesome-file.sql",
                None,
            )
            .await
            .unwrap_or_else(|e| panic!("structure_dump: {e}"));
        check(
            "L1657",
            &(mock.calls() == ["structure_dump(awesome-file.sql, None)"]
                && other.calls().is_empty()),
        );
        if let Some(built_in) = BuiltIn::new(&cx, scheme).await {
            built_in.create().await;
            built_in.fill().await;
            let dumped = built_in
                .tasks
                .structure_dump(&built_in.config, &built_in.file, None);
            dumped
                .await
                .unwrap_or_else(|e| panic!("structure_dump: {e}"));
            let text = std::fs::read_to_string(&built_in.file).unwrap_or_default();
            let done = text.contains("CREATE TABLE") && text.contains("kept");
            built_in.drop().await;
            check_held("L1657#0", &["assert"], done);
        }
    }
}

#[tokio::test]
async fn tasks__database_tasks__test_k_structure_load() {
    let cx = Cx::new(&[]).await;
    for (scheme, rails) in SCHEMES {
        use_test(&format!("test_{rails}_structure_load"));
        let (tasks, mock, other) = recording_for(scheme);
        tasks
            .structure_load(
                &DbConfig::primary(&format!("{scheme}://adapter")),
                "awesome-file.sql",
                None,
            )
            .await
            .unwrap_or_else(|e| panic!("structure_load: {e}"));
        check(
            "L1674",
            &(mock.calls() == ["structure_load(awesome-file.sql, None)"]
                && other.calls().is_empty()),
        );
        if let Some(built_in) = BuiltIn::new(&cx, scheme).await {
            built_in.create().await;
            std::fs::write(
                &built_in.file,
                "CREATE TABLE kept (id INTEGER PRIMARY KEY);\n",
            )
            .unwrap_or_else(|e| panic!("write: {e}"));
            let loaded = built_in
                .tasks
                .structure_load(&built_in.config, &built_in.file, None);
            loaded
                .await
                .unwrap_or_else(|e| panic!("structure_load: {e}"));
            let done = built_in.kept().await == Some(true);
            built_in.drop().await;
            check_held("L1674#0", &["assert"], done);
        }
    }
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
