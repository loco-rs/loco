//! The migrator's own two tables under another name: every task on the database knows them.
use loco_orm::migrate::prelude::*;
use loco_orm::migrate::{DatabaseTasks, DbConfig, DumpOptions, EnvConfigs, TableNames};
use loco_orm::migrate::{InternalMetadata, MigrateOptions, SchemaMigration};
use loco_orm::{ConnectOptions, Db, Error};

use super::common::{dbs, pg_server_url, F};
use super::support::{targets, File};
use super::{number, run, text};

/// How a migrator names its tables.
#[derive(Clone, Copy, Debug)]
enum Named {
    Prefix,
    Suffix,
    Own,
}

const ALL: [Named; 3] = [Named::Prefix, Named::Suffix, Named::Own];

impl Named {
    const fn tables(self) -> (&'static str, &'static str) {
        match self {
            Self::Prefix => ("p_schema_migrations", "p_ar_internal_metadata"),
            Self::Suffix => ("schema_migrations_s", "ar_internal_metadata_s"),
            Self::Own => ("ledger", "facts"),
        }
    }

    /// Where the migration's `users` table ends up.
    const fn users(self) -> &'static str {
        match self {
            Self::Prefix => "p_users",
            Self::Suffix => "users_s",
            Self::Own => "users",
        }
    }

    fn migrator(self, db: &Db) -> Migrator<'_> {
        let migrator = Migrator::new(db, users()).environment("test");
        match self {
            Self::Prefix => migrator.table_names(&TableNames::new("p_", "")),
            Self::Suffix => migrator.table_names(&TableNames::new("", "_s")),
            Self::Own => migrator
                .ledger_table("ledger")
                .internal_metadata(InternalMetadata::new().table("facts")),
        }
    }

    fn options(self, options: ConnectOptions) -> ConnectOptions {
        let (ledger, metadata) = self.tables();
        options
            .ledger_table(ledger)
            .internal_metadata(InternalMetadata::new().table(metadata))
    }
}

fn users() -> Migrations {
    Migrations::new().add(
        7,
        "users",
        F(|s| {
            s.create_table("users", |t| {
                t.id();
                t.string("name");
            });
        }),
    )
}

/// Remove what an earlier naming left.
async fn clear(db: &Db) {
    for named in ALL {
        let (ledger, metadata) = named.tables();
        for table in [ledger, metadata, named.users()] {
            run(db, &format!("DROP TABLE IF EXISTS {table}")).await;
        }
    }
}

async fn count(db: &Db, table: &str) -> i64 {
    number(db, &format!("SELECT count(*) FROM {table}")).await
}

async fn environment(db: &Db, table: &str) -> Option<String> {
    let sql = format!("SELECT value FROM {table} WHERE key = 'environment'");
    text(db, &sql).await
}

#[tokio::test]
async fn truncate_all_keeps_the_tables_of_the_migrator() {
    for db in dbs("own_mg_ledger_truncate").await {
        for named in ALL {
            clear(&db).await;
            let (ledger, metadata) = named.tables();
            named.migrator(&db).up().await.unwrap();
            run(
                &db,
                &format!("INSERT INTO {} (name) VALUES ('a')", named.users()),
            )
            .await;

            let emptied = DatabaseTasks::truncate_all(&db).await.unwrap();
            assert_eq!(emptied, [named.users()], "{named:?}");
            assert_eq!(count(&db, named.users()).await, 0);
            assert_eq!(count(&db, ledger).await, 1, "{named:?}");
            let kept = environment(&db, metadata).await;
            assert_eq!(kept.as_deref(), Some("test"), "{named:?}");
            let again = named.migrator(&db).up().await.unwrap();
            assert!(again.is_empty(), "{named:?}: ran again: {again:?}");
        }
    }
}

/// Another process than the one that migrated: the names come with the connection.
#[tokio::test]
async fn a_database_told_the_names_needs_no_migrator() {
    let file = File::new("ledger_told");
    let mut both = targets("own_mg_ledger_told").await;
    both[0] = ConnectOptions::new(file.url());
    for options in both {
        for named in ALL {
            let (ledger, metadata) = named.tables();
            let first = Db::connect_with(options.clone()).await.unwrap();
            clear(&first).await;
            named.migrator(&first).up().await.unwrap();
            first.close().await;

            let db = Db::connect_with(named.options(options.clone()))
                .await
                .unwrap();
            assert_eq!(db.ledger_table_name(), ledger);
            assert_eq!(db.internal_metadata().name(), metadata);
            let emptied = DatabaseTasks::truncate_all(&db).await.unwrap();
            assert_eq!(emptied, [named.users()], "{named:?}");
            assert_eq!(count(&db, ledger).await, 1, "{named:?}");

            // A migrator starts from them, and does not put its affixes around them again.
            let affixes = match named {
                Named::Prefix => TableNames::new("p_", ""),
                Named::Suffix => TableNames::new("", "_s"),
                Named::Own => TableNames::default(),
            };
            let migrator = Migrator::new(&db, users()).table_names(&affixes);
            assert_eq!(migrator.ledger_table_name(), ledger);
            assert!(migrator.up().await.unwrap().is_empty(), "{named:?}");

            // The tasks that take the database read the same tables.
            let status = DatabaseTasks::migrate_status(&db, &users()).await.unwrap();
            assert!(status.contains("up"), "{status}");
            let tasks = DatabaseTasks::new("db").protected_environments(&["test"]);
            let refused = tasks.check_protected_environments(&db, "test").await;
            assert!(
                matches!(refused, Err(Error::ProtectedEnvironment { .. })),
                "{named:?}: {refused:?}"
            );
            let outcome = tasks
                .migrate(&db, &users(), &MigrateOptions::default())
                .await
                .unwrap();
            assert!(outcome.applied.is_empty(), "{named:?}");
            assert_eq!(db.schema_cache_version().await.unwrap(), 7, "{named:?}");
            db.close().await;
        }
    }
}

/// Nothing told this database the names, so nothing is emptied.
#[tokio::test]
async fn truncate_all_refuses_a_ledger_it_was_not_told_about() {
    let file = File::new("ledger_unknown");
    let mut both = targets("own_mg_ledger_unknown").await;
    both[0] = ConnectOptions::new(file.url());
    for options in both {
        for named in ALL {
            let first = Db::connect_with(options.clone()).await.unwrap();
            clear(&first).await;
            named.migrator(&first).up().await.unwrap();
            run(
                &first,
                &format!("INSERT INTO {} (name) VALUES ('a')", named.users()),
            )
            .await;
            first.close().await;

            let db = Db::connect_with(options.clone()).await.unwrap();
            let refused = DatabaseTasks::truncate_all(&db).await.unwrap_err();
            assert!(matches!(refused, Error::Configuration(_)), "{refused:?}");
            assert!(refused.to_string().contains(named.tables().0), "{refused}");
            assert_eq!(count(&db, named.users()).await, 1, "{named:?}");
            assert_eq!(count(&db, named.tables().0).await, 1, "{named:?}");

            // Only the metadata has another name.
            run(&db, &format!("DROP TABLE {}", named.tables().0)).await;
            let refused = DatabaseTasks::truncate_all(&db).await.unwrap_err();
            assert!(refused.to_string().contains(named.tables().1), "{refused}");
            db.close().await;
        }
    }
}

/// A ledger and metadata the app keeps itself, as Rails' `pool.schema_migration` with a prefix, beside the migrator's.
#[tokio::test]
async fn truncate_all_keeps_what_the_app_keeps_by_hand() {
    for db in dbs("own_ml_by_hand").await {
        let db = &db;
        Migrator::new(db, users()).up().await.unwrap();
        let ledger = SchemaMigration::new().named_with("q_", "");
        ledger.create_table(db).await.unwrap();
        ledger.create_version(db, "1").await.unwrap();
        let metadata = InternalMetadata::new().named_with("q_", "");
        metadata.create_table(db).await.unwrap();
        metadata.set(db, "about", "books").await.unwrap();
        run(db, "INSERT INTO users (name) VALUES ('ada')").await;
        let emptied = DatabaseTasks::truncate_all(db).await.unwrap();
        assert_eq!(emptied, ["users"]);
        assert_eq!(count(db, "users").await, 0);
        assert_eq!(count(db, "q_schema_migrations").await, 1);
        assert_eq!(count(db, "q_ar_internal_metadata").await, 1);
    }
}

/// A table of the app that only looks like one of them is the app's.
#[tokio::test]
async fn truncate_all_empties_a_table_of_the_app_with_similar_columns() {
    for db in dbs("own_mg_ledger_similar").await {
        Migrator::new(&db, Migrations::new()).up().await.unwrap();
        run(&db, "CREATE TABLE settings (key varchar(20), value varchar(20), created_at timestamp, updated_at timestamp)").await;
        run(
            &db,
            "INSERT INTO settings (key, value) VALUES ('colour', 'red')",
        )
        .await;
        run(
            &db,
            "CREATE TABLE schema_migrations_other (version varchar(20))",
        )
        .await;
        run(&db, "INSERT INTO schema_migrations_other VALUES ('1')").await;
        let emptied = DatabaseTasks::truncate_all(&db).await.unwrap();
        assert_eq!(emptied, ["schema_migrations_other", "settings"]);
        assert_eq!(count(&db, "settings").await, 0);
    }
}

#[tokio::test]
async fn a_dump_leaves_the_tables_out_and_names_the_versions() {
    for db in dbs("own_mg_ledger_dump").await {
        for named in ALL {
            clear(&db).await;
            named.migrator(&db).up().await.unwrap();
            let dump = db
                .dump_schema(&DumpOptions::new().versions())
                .await
                .unwrap();
            let tables: Vec<&str> = dump.tables.iter().map(|t| t.name.as_str()).collect();
            assert_eq!(tables, [named.users()], "{named:?}");
            assert_eq!(dump.versions, Some(vec![7]), "{named:?}");
            let insert = db.dump_schema_versions().await.unwrap();
            let ledger = named.tables().0;
            assert_eq!(
                insert,
                format!("INSERT INTO \"{ledger}\" (version) VALUES\n('7');")
            );
        }
    }
}

/// The app's ledger beside one a library keeps: both stay, and the app's is the database's.
#[tokio::test]
async fn two_migrators_on_one_database() {
    for db in dbs("own_mg_ledger_two").await {
        Migrator::new(&db, users()).up().await.unwrap();
        let other = Migrations::new().add(9, "other", F(|s| s.execute("SELECT 1")));
        let other = Migrator::new(&db, other).ledger_table("library_migrations");
        other.up().await.unwrap();
        assert_eq!(DatabaseTasks::truncate_all(&db).await.unwrap(), ["users"]);
        assert_eq!(count(&db, "library_migrations").await, 1);
        let dump = db
            .dump_schema(&DumpOptions::new().versions())
            .await
            .unwrap();
        assert_eq!(dump.versions, Some(vec![7]));
        assert_eq!(dump.tables.len(), 1);
    }
}

#[tokio::test]
async fn the_tasks_of_a_configuration_take_the_names_from_it() {
    let file = File::new("ledger_config");
    let mut urls = vec![file.url()];
    if targets("own_mg_ledger_config").await.len() > 1 {
        let url = pg_server_url().unwrap();
        let sep = if url.contains('?') { '&' } else { '?' };
        urls.push(format!(
            "{url}{sep}options=-c%20search_path%3Down_mg_ledger_config"
        ));
    }
    for url in urls {
        let options = ConnectOptions::new(url.clone());
        for named in ALL {
            let (ledger, metadata) = named.tables();
            let db = Db::connect_with(options.clone()).await.unwrap();
            clear(&db).await;
            named.migrator(&db).up().await.unwrap();
            let config = DbConfig::primary(&url)
                .ledger_table(ledger)
                .internal_metadata_table(metadata);
            let configs = EnvConfigs::new().env("test", vec![config.clone()]);
            let emptied = DatabaseTasks::truncate_current(&configs, "test").await;
            assert_eq!(
                emptied.unwrap(),
                [("primary".to_owned(), vec![named.users().to_owned()])]
            );
            assert_eq!(count(&db, ledger).await, 1, "{named:?}");

            let tasks = DatabaseTasks::new("db").protected_environments(&["test"]);
            let refused = tasks.drop_checked(&config, "test").await;
            assert!(
                matches!(refused, Err(Error::ProtectedEnvironment { .. })),
                "{named:?}: {refused:?}"
            );
            db.close().await;
        }
    }
}

/// What a refusal tells to repair is the table this database has.
#[tokio::test]
async fn a_refusal_names_the_ledger() {
    for db in dbs("own_mg_ledger_refusal").await {
        run(&db, "CREATE TABLE strangers (id integer)").await;
        for named in ALL {
            let ledger = named.tables().0;
            let refused = named.migrator(&db).prepare(None, &[]).await.unwrap_err();
            assert!(
                matches!(refused, Error::UnrecordedDatabase { .. }),
                "{refused:?}"
            );
            let said = refused.to_string().replace(ledger, "THE LEDGER");
            assert_eq!(said.matches("THE LEDGER").count(), 2, "{said}");
            assert!(!said.contains("schema_migrations"), "{said}");
        }
        run(&db, "CREATE TABLE seaql_migrations (version varchar NOT NULL PRIMARY KEY, applied_at bigint NOT NULL)").await;
        run(&db, "INSERT INTO seaql_migrations VALUES ('m1_one', 1)").await;
        for named in ALL {
            let refused = named.migrator(&db).up().await.unwrap_err();
            assert!(
                matches!(refused, Error::UnimportedMigrations { .. }),
                "{refused:?}"
            );
            let said = refused.to_string();
            assert!(said.contains(&format!("`{}`", named.tables().0)), "{said}");
        }
    }
}

/// Rails' migrator knows the environment of its connection: every run stores it.
#[tokio::test]
async fn the_environment_of_the_database_is_stored_by_a_run() {
    for options in targets("own_mg_ledger_env").await {
        let db = Db::connect_with(options.environment("staging"))
            .await
            .unwrap();
        Migrator::new(&db, users()).up().await.unwrap();
        let stored = async || environment(&db, "ar_internal_metadata").await;
        assert_eq!(stored().await.as_deref(), Some("staging"));
        let migrator = Migrator::new(&db, users()).environment("test");
        migrator.up().await.unwrap();
        assert_eq!(stored().await.as_deref(), Some("test"));
    }
}

/// `schema_migrations` can be a table of another tool: the message says so, and it is left alone.
#[tokio::test]
async fn a_ledger_with_other_columns_is_named() {
    for db in dbs("mg_foreign_ledger").await {
        for columns in ["id bigint, note text", "version varchar(255)"] {
            run(&db, &format!("CREATE TABLE schema_migrations ({columns})")).await;
            let migrator = Migrator::new(&db, Migrations::new().add(1, "one", F(|_| {})));
            let errors = [
                migrator.up().await.map(drop).unwrap_err(),
                migrator.status().await.map(drop).unwrap_err(),
                migrator.down(1).await.map(drop).unwrap_err(),
            ];
            let first = columns.split(' ').next().unwrap();
            for error in errors {
                let text = error.to_string();
                assert!(
                    text.contains(&format!("`schema_migrations` has the columns {first}"))
                        && text.contains("ledger_table"),
                    "{text}"
                );
            }
            run(&db, "DROP TABLE schema_migrations").await;
        }
        run(&db, "CREATE TABLE schema_migrations (id bigint)").await;
        let text = db
            .dump_schema(&DumpOptions::new().versions())
            .await
            .unwrap_err();
        assert!(text.to_string().contains("has the columns id"), "{text}");
    }
}

/// Two migrators may share one of their tables; every pair of names is known, each once.
#[tokio::test]
async fn migrators_that_share_a_table_are_both_known() {
    let pairs: [(_, _, fn(&mut Schema)); 6] = [
        ("ledger", "facts", |s| {
            s.execute("CREATE TABLE t1 (id integer)")
        }),
        ("ledger", "more_facts", |s| {
            s.execute("CREATE TABLE t2 (id integer)")
        }),
        ("other_ledger", "facts", |s| {
            s.execute("CREATE TABLE t3 (id integer)")
        }),
        ("ledger", "facts", |s| {
            s.execute("CREATE TABLE t4 (id integer)")
        }),
        // One of the two default names.
        ("schema_migrations", "default_facts", |s| {
            s.execute("CREATE TABLE t5 (id integer)")
        }),
        ("default_ledger", "ar_internal_metadata", |s| {
            s.execute("CREATE TABLE t6 (id integer)")
        }),
    ];
    for db in dbs("own_mg_ledger_shared").await {
        for (n, (ledger, metadata, make)) in (1_i64..).zip(pairs) {
            let one = Migrations::new().add(n, "one", F(make));
            Migrator::new(&db, one)
                .ledger_table(ledger)
                .internal_metadata(InternalMetadata::new().table(metadata))
                .environment("test")
                .up()
                .await
                .unwrap();
        }
        for table in ["t1", "t2", "t3", "t4", "t5", "t6"] {
            run(&db, &format!("INSERT INTO {table} VALUES (1)")).await;
        }
        let mut emptied = DatabaseTasks::truncate_all(&db).await.unwrap();
        emptied.sort();
        assert_eq!(emptied, ["t1", "t2", "t3", "t4", "t5", "t6"]);
        let all = [
            "facts",
            "more_facts",
            "default_facts",
            "ar_internal_metadata",
        ];
        for metadata in all {
            let kept = environment(&db, metadata).await;
            assert_eq!(kept.as_deref(), Some("test"), "{metadata}");
        }
        // The environment in each is asked.
        let tasks = DatabaseTasks::new("db");
        for metadata in all {
            let store = async |value| {
                let set =
                    format!("UPDATE {metadata} SET value = '{value}' WHERE key = 'environment'");
                run(&db, &set).await;
            };
            let asked = tasks.check_protected_environments(&db, "test").await;
            assert!(asked.is_ok(), "{metadata}: {asked:?}");
            store("production").await;
            let refused = tasks.check_protected_environments(&db, "test").await;
            assert!(
                matches!(refused, Err(Error::ProtectedEnvironment { .. })),
                "{metadata}: {refused:?}"
            );
            store("test").await;
        }
    }
}

/// A table that looks like the migrator's metadata stops `truncate_all`, unless the metadata has
/// its own table: then it is the app's.
#[tokio::test]
async fn a_metadata_table_nobody_named_is_not_emptied() {
    for db in dbs("own_lg_metadata").await {
        for sql in [
            "CREATE TABLE facts (key varchar(20), value text, created_at text, updated_at text)",
            "INSERT INTO facts (key, value) VALUES ('environment', 'production')",
        ] {
            run(&db, sql).await;
        }
        let refused = DatabaseTasks::truncate_all(&db).await.unwrap_err();
        assert!(refused.to_string().contains("`facts`"), "{refused}");
        assert_eq!(count(&db, "facts").await, 1);

        let sql = "CREATE TABLE ar_internal_metadata \
                   (key varchar(20), value text, created_at text, updated_at text)";
        run(&db, sql).await;
        assert_eq!(DatabaseTasks::truncate_all(&db).await.unwrap(), ["facts"]);
        assert_eq!(count(&db, "facts").await, 0);
    }
}

/// So does a table with only a `version`, unless the ledger has its own.
#[tokio::test]
async fn a_ledger_nobody_named_is_not_emptied() {
    for db in dbs("own_lg_lone").await {
        run(&db, "CREATE TABLE books (title text)").await;
        run(&db, "CREATE TABLE releases (version varchar(20))").await;
        run(&db, "INSERT INTO releases VALUES ('1')").await;
        let refused = DatabaseTasks::truncate_all(&db).await.unwrap_err();
        assert!(refused.to_string().contains("`releases`"), "{refused}");
        assert_eq!(count(&db, "releases").await, 1);

        run(&db, "CREATE TABLE schema_migrations (version varchar(20))").await;
        let emptied = DatabaseTasks::truncate_all(&db).await.unwrap();
        assert_eq!(emptied, ["books", "releases"]);
        assert_eq!(count(&db, "releases").await, 0);
    }
}

/// A ledger with the right columns that cannot be read: the database's own error is given.
#[tokio::test]
async fn a_ledger_that_fails_for_another_reason_says_so() {
    for db in dbs("own_lg_broken").await {
        run(
            &db,
            "CREATE VIEW schema_migrations AS SELECT 1 AS version, 'one' AS name, \
             '2024-01-01' AS applied_at, false AS dirty, \
             abs(-9223372036854775807 - 1) AS completed_operations",
        )
        .await;
        let migrator = Migrator::new(&db, Migrations::new().add(1, "one", F(|_| {})));
        let said = migrator.up().await.unwrap_err().to_string();
        assert!(!said.contains("has the columns"), "{said}");
    }
}
