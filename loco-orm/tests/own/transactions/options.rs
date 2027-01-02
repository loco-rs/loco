//! What a connection is opened with, and databases made and dropped.

use std::time::Duration;

use loco_orm::{
    disable_prepared_statements, raw, set_disable_prepared_statements, ConnectOptions,
    CreateDatabase, CreateOptions, Db, Dialect, Error, Isolation, SessionValue, TxOptions,
};

use super::{alone, common, count, dbs, run, statements, targets, File, Log};

async fn show(db: &Db, setting: &str) -> String {
    raw::query::<(String,)>("SELECT current_setting($1)")
        .bind(setting.to_owned())
        .one()
        .on(db)
        .await
        .unwrap()
        .0
}

/// The URL of the server under test with another database name.
fn other_database(name: &str) -> Option<String> {
    let url = common::pg_server_url().ok()?;
    let (base, _) = url.split_once('?').unwrap_or((&url, ""));
    Some(format!("{}/{name}", base.rsplit_once('/').unwrap().0))
}

/// A password in the URL is not in the debug output; the user, the host and the database are.
#[test]
fn debug_output_of_connect_options_hides_passwords() {
    let shown = format!(
        "{:?}",
        ConnectOptions::new("postgres://me:hunter2@db.local/app")
            .replica_url("postgres://reader:swordfish@replica.local")
    );
    assert!(shown.contains("postgres://me:***@db.local/app"), "{shown}");
    assert!(
        shown.contains("postgres://reader:***@replica.local"),
        "{shown}"
    );
    assert!(!shown.contains("hunter2") && !shown.contains("swordfish"));
    let shown = format!("{:?}", ConnectOptions::new("sqlite://a.db"));
    assert!(shown.contains("sqlite://a.db"), "{shown}");
}

/// A handle's debug output names its database, never its settings.
#[tokio::test]
async fn debug_output_of_a_database_names_the_dialect() {
    let db = Db::connect("sqlite::memory:").await.unwrap();
    let shown = format!("{db:?}");
    assert!(
        shown.starts_with("Db {") && shown.contains("Sqlite"),
        "{shown}"
    );
}

/// A misspelled pragma is reported; SQLite itself ignores it.
#[test]
fn an_unknown_pragma_is_warned_about() {
    let options = ConnectOptions::new("sqlite::memory:")
        .pragma("cache_size", "100")
        .pragma("cashe_size", "100");
    assert_eq!(options.warnings(), ["Unknown SQLite pragma: cashe_size"]);
    assert!(ConnectOptions::new("sqlite::memory:").warnings().is_empty());
}

/// `database_exists` looks for the file and makes none.
#[tokio::test]
async fn a_sqlite_database_exists_once_its_file_does() {
    let file = File::new("exists");
    let options = ConnectOptions::new(file.url());
    assert!(!options.database_exists().unwrap());
    assert!(!Db::database_exists(&file.url()).await.unwrap());
    assert!(!options.database_exists().unwrap(), "asking made no file");
    Db::connect(&file.url()).await.unwrap().close().await;
    assert!(options.database_exists().unwrap());
    assert!(Db::database_exists(&file.url()).await.unwrap());
}

/// A SQLite database is created with its missing folders, once, and dropped once.
#[tokio::test]
async fn a_sqlite_database_is_created_and_dropped_once() {
    let file = File::new("create");
    let path = file.0.join("deep/er/b.db");
    let url = format!("sqlite://{}?mode=rwc", path.display());
    assert!(Db::create_database(&url, None).await.unwrap());
    assert!(path.exists());
    assert!(!Db::create_database(&url, None).await.unwrap());
    let with = CreateDatabase::new();
    assert!(!Db::create_database_with(&url, &with).await.unwrap());
    std::fs::write(path.with_extension("db-wal"), "").unwrap();
    assert!(Db::drop_database(&url).await.unwrap());
    assert!(!path.exists() && !path.with_extension("db-wal").exists());
    assert!(!Db::drop_database(&url).await.unwrap());
    assert!(!Db::drop_database_forced(&url).await.unwrap());
    assert!(Db::create_database_with(&url, &with).await.unwrap());
    assert!(path.exists());
}

/// PostgreSQL: a database is created with the options given, says so when it is already there, passes on what the
/// server refuses, and is dropped under open connections only when forced.
#[tokio::test]
async fn a_postgresql_database_is_created_and_dropped() {
    let Some(url) = other_database(&format!("loco_own_created_{}", std::process::id())) else {
        return;
    };
    Db::drop_database_forced(&url).await.unwrap();
    assert!(!Db::database_exists(&url).await.unwrap());
    let options = CreateOptions {
        encoding: Some("SQL_ASCII".to_owned()),
        collation: Some("C".to_owned()),
        ctype: Some("C".to_owned()),
        ..CreateOptions::default()
    };
    assert!(Db::create_database_options(&url, &options).await.unwrap());
    assert!(Db::database_exists(&url).await.unwrap());
    assert!(!Db::create_database_options(&url, &options).await.unwrap());
    assert!(!Db::create_database(&url, None).await.unwrap());

    let db = Db::connect(&url).await.unwrap();
    assert_eq!(show(&db, "server_encoding").await, "SQL_ASCII");
    let refused = Db::drop_database(&url).await.unwrap_err();
    assert!(refused.to_string().contains("other users"), "{refused}");
    assert!(Db::drop_database_forced(&url).await.unwrap());
    db.close().await;
    assert!(!Db::drop_database_forced(&url).await.unwrap());
    assert!(!Db::drop_database(&url).await.unwrap());

    let with = CreateDatabase::new().template("no_such_template");
    let refused = Db::create_database_with(&url, &with).await.unwrap_err();
    assert!(
        refused.to_string().contains("no_such_template"),
        "{refused}"
    );
    let with = CreateDatabase::new()
        .template("template0")
        .encoding("SQL_ASCII")
        .collation("C");
    assert!(Db::create_database_with(&url, &with.ctype("C"))
        .await
        .unwrap());
    assert!(Db::drop_database(&url).await.unwrap());
}

/// PostgreSQL: of several processes creating one database at the same moment, one creates it and the others learn it
/// was there.
#[tokio::test]
async fn a_database_created_by_several_at_once_is_created_by_one() {
    let Some(url) = other_database(&format!("loco_own_raced_{}", std::process::id())) else {
        return;
    };
    for _ in 0..3 {
        Db::drop_database_forced(&url).await.unwrap();
        let (a, b, c, d) = tokio::join!(
            Db::create_database(&url, None),
            Db::create_database(&url, None),
            Db::create_database(&url, None),
            Db::create_database(&url, None),
        );
        let made = [a, b, c, d].map(|made| made.unwrap());
        assert_eq!(made.iter().filter(|made| **made).count(), 1, "{made:?}");
    }
    Db::drop_database_forced(&url).await.unwrap();
}

/// `CreateOptions` on a database made from another locale starts from the empty template.
#[test]
fn create_options_read_as_the_statement() {
    assert_eq!(CreateOptions::default().render(), "ENCODING='UTF8'");
    let options = CreateOptions {
        locale_provider: Some("icu".to_owned()),
        locale: Some("de-DE".to_owned()),
        owner: Some("me".to_owned()),
        ..CreateOptions::default()
    };
    let sql = options.render();
    assert!(sql.contains("template0") && sql.contains("de-DE"), "{sql}");
    assert!(sql.contains("OWNER=\"me\""), "{sql}");
}

/// A database that does not exist is told apart from a server that is not there.
#[tokio::test]
async fn a_missing_database_and_a_missing_server_are_different_errors() {
    if let Some(url) = other_database("loco_own_nowhere") {
        let error = Db::connect(&url).await.unwrap_err();
        assert!(
            matches!(&error, Error::NoDatabase { name, .. } if name == "loco_own_nowhere"),
            "{error}"
        );
        let refused = url.replacen("://orm:orm@", "://nobody_here:x@", 1);
        if refused != url {
            let error = Db::connect(&refused).await.unwrap_err();
            assert!(!matches!(error, Error::NoDatabase { .. }), "{error}");
        }
    }
    let options = ConnectOptions::new("postgres://me@127.0.0.1:1/none")
        .acquire_timeout(Duration::from_millis(500));
    let error = Db::connect_with(options).await.unwrap_err();
    assert!(
        matches!(
            error,
            Error::ConnectionNotEstablished(_) | Error::ConnectionLost { .. }
        ),
        "{error}"
    );
}

/// PostgreSQL: session variables are set on every connection, in the forms Rails' `variables:` takes; one that is
/// unset stays as the server has it.
#[tokio::test]
async fn session_variables_are_set_on_every_connection() {
    let Some(options) = targets("own_opt_vars").await.pop() else {
        return;
    };
    // Only SQLite answers without a server.
    if options.database_exists().is_ok() {
        return;
    }
    let plain = Db::connect_with(options.clone()).await.unwrap();
    let was = show(&plain, "statement_timeout").await;
    let db = Db::connect_with(
        options
            .session_variable("application_name", SessionValue::text("it's me"))
            .session_variable("enable_seqscan", SessionValue::Off)
            .session_variable("quote_all_identifiers", true.into())
            .session_variable("work_mem", SessionValue::text("7MB"))
            .session_variable("work_mem", SessionValue::Default)
            .session_variable("no.such_thing", SessionValue::Unset)
            .session_variable("app.user", SessionValue::text("7"))
            .session_variable("app.order", SessionValue::text("8"))
            .schema_search_path(&[])
            .max_connections(2),
    )
    .await
    .unwrap();
    let (one, two) = (db.acquire().await.unwrap(), db.acquire().await.unwrap());
    for connection in [&one, &two] {
        let row = raw::query::<(String, String, String, String)>(
            "SELECT current_setting('application_name'), current_setting('enable_seqscan'), \
             current_setting('quote_all_identifiers'), current_setting('search_path')",
        )
        .one()
        .on(connection)
        .await
        .unwrap();
        let want = ["it's me", "off", "on", "own_opt_vars"].map(str::to_owned);
        assert_eq!(<[String; 4]>::from(row), want);
    }
    one.reset().await.unwrap();
    for name in ["app.user", "app.order"] {
        let sql = format!("SELECT current_setting('{name}')");
        let value = raw::query::<(String,)>(&sql).one().on(&one).await.unwrap();
        assert_eq!(value.0, if name == "app.user" { "7" } else { "8" });
    }
    drop((one, two));
    assert_ne!(show(&db, "work_mem").await, "7MB");
    assert_eq!(show(&db, "statement_timeout").await, was);
    db.close().await;
    plain.close().await;
}

/// PostgreSQL: the schemas of the search path are quoted names, in order.
#[tokio::test]
async fn the_search_path_is_the_schemas_given() {
    let Ok(url) = common::pg_server_url() else {
        return;
    };
    let options = ConnectOptions::new(url).schema_search_path(&["Odd name", "public"]);
    let db = Db::connect_with(options.clone()).await.unwrap();
    assert_eq!(show(&db, "search_path").await, "\"Odd name\", public");
    db.close().await;
    let options = options.schema_search_path_sql("pg_catalog");
    let db = Db::connect_with(options).await.unwrap();
    assert_eq!(show(&db, "search_path").await, "pg_catalog");
    db.close().await;
}

/// Without prepared statements none is kept; switching them back on keeps a size chosen before.
#[tokio::test]
async fn prepared_statements_are_kept_only_when_on() {
    {
        for options in targets("own_opt_ps").await {
            for (options, on) in [
                (options.clone(), true),
                (options.clone().prepared_statements(false), false),
                (
                    options
                        .clone()
                        .prepared_statements(false)
                        .prepared_statements(true),
                    true,
                ),
                (
                    options
                        .clone()
                        .statement_cache_capacity(0)
                        .prepared_statements(true),
                    true,
                ),
            ] {
                let db = Db::connect_with(options.max_connections(1)).await.unwrap();
                assert_eq!(db.prepared_statements_enabled(), on);
                raw::query::<(i64,)>("SELECT CAST(1 AS bigint)")
                    .one()
                    .on(&db)
                    .await
                    .unwrap();
                assert_eq!(db.prepared_statements().len(), usize::from(on));
                db.close().await;
            }
            // A capacity of one keeps the last statement only.
            let options = options
                .statement_cache_capacity(1)
                .prepared_statements(true);
            let db = Db::connect_with(options.max_connections(1)).await.unwrap();
            for n in 1..=3 {
                let sql = format!("SELECT CAST({n} AS bigint)");
                raw::query::<(i64,)>(&sql).one().on(&db).await.unwrap();
            }
            assert!(
                db.prepared_statements().len() <= 1,
                "{:?}",
                db.prepared_statements()
            );
            db.close().await;
        }
    }
}

/// `prepared_statements` names what a connection prepared, and nothing once the cache is cleared.
#[tokio::test]
async fn prepared_statements_are_listed_until_cleared() {
    for db in dbs("own_opt_list").await {
        db.clear_statement_cache().await;
        let sql = "SELECT count(*) FROM rows_of WHERE title = 'listed'";
        raw::query::<(i64,)>(sql).one().on(&db).await.unwrap();
        assert_eq!(db.prepared_statements(), [sql]);
        db.clear_statement_cache().await;
        assert!(db.prepared_statements().is_empty());
        db.close().await;
    }
}

/// Prepared statements can be switched off for the whole process.
#[tokio::test]
async fn prepared_statements_off_for_the_process() {
    if !alone("LOCO_OWN_PS_OFF", "1") {
        return;
    }
    assert!(!disable_prepared_statements());
    set_disable_prepared_statements(true);
    assert!(disable_prepared_statements());
    for db in dbs("own_opt_off").await {
        assert!(!db.prepared_statements_enabled());
        assert_eq!(count(&db, "rows_of").await, 0);
        assert!(db.prepared_statements().is_empty());
        db.close().await;
    }
}

/// `configure_connection` runs for each connection opened, not for each statement.
#[tokio::test]
async fn configure_connection_runs_once_per_connection() {
    for options in targets("own_opt_conf").await {
        let log = Log::default();
        let seen = log.clone();
        let db = Db::connect_with(options.max_connections(1).configure_connection(move || {
            seen.push("configured");
            async { Ok(()) }
        }))
        .await
        .unwrap();
        run(&db, "SELECT 1").await;
        run(&db, "SELECT 1").await;
        assert_eq!(log.all().len(), 1);
        db.close().await;
    }
}

/// A SQLite connection opened with `read_uncommitted` returns to it after a transaction that asked for it, and a
/// transaction that did not ask leaves it as it was.
#[tokio::test]
async fn read_uncommitted_is_put_back_after_the_transaction() {
    for (before, value) in [(1, Some("1")), (0, None), (0, Some("0"))] {
        let file = File::new(&format!("uncommitted-{before}-{}", value.is_some()));
        let mut options = ConnectOptions::new(file.url())
            .shared_cache(true)
            .max_connections(1);
        if let Some(value) = value {
            options = options.pragma("read_uncommitted", value);
        }
        let db = Db::connect_with(options).await.unwrap();
        let mode = async || {
            raw::query::<(i64,)>("PRAGMA read_uncommitted")
                .one()
                .on(&db)
                .await
                .unwrap()
                .0
        };
        assert_eq!(mode().await, before);
        let tx = db
            .begin_with(TxOptions::new().isolation(Isolation::ReadUncommitted))
            .await
            .unwrap();
        let inside = raw::query::<(i64,)>("PRAGMA read_uncommitted")
            .one()
            .on(&tx)
            .await
            .unwrap();
        assert_eq!(inside.0, 1);
        tx.commit().await.unwrap();
        assert_eq!(mode().await, before);
        db.close().await;
    }
}

/// PostgreSQL has extensions; SQLite does not.
#[tokio::test]
async fn only_postgresql_supports_extensions() {
    for db in dbs("own_opt_ext").await {
        assert_eq!(db.supports_extensions(), db.dialect() == Dialect::Postgres);
        db.close().await;
    }
}

/// Transaction options say what they ask of PostgreSQL in the `BEGIN`; SQLite refuses the ones it has no form for.
#[tokio::test]
async fn transaction_options_are_sent_or_refused() {
    let short = Duration::from_millis(1500);
    let cases = [
        ("read_only", TxOptions::new().read_only()),
        ("deferrable", TxOptions::new().deferrable()),
        ("lock_timeout", TxOptions::new().lock_timeout(short)),
        (
            "statement_timeout",
            TxOptions::new().statement_timeout(short),
        ),
    ];
    for db in dbs("own_opt_tx").await {
        for (what, options) in cases.clone() {
            let begun = db.begin_with(options).await;
            if db.dialect() == Dialect::Sqlite {
                let refused = begun.map(|_| ()).unwrap_err();
                assert!(
                    matches!(refused, Error::Unsupported { .. }),
                    "{what}: {refused}"
                );
                continue;
            }
            let tx = begun.unwrap();
            let setting = match what {
                "read_only" => "transaction_read_only",
                "deferrable" => "transaction_deferrable",
                other => other,
            };
            let value = raw::query::<(String,)>("SELECT current_setting($1)")
                .bind(setting.to_owned())
                .one()
                .on(&tx)
                .await
                .unwrap()
                .0;
            let want = if what.ends_with("timeout") {
                "1500ms"
            } else {
                "on"
            };
            assert_eq!(value, want, "{what}");
            tx.commit().await.unwrap();
            assert_ne!(
                show(&db, setting).await,
                want,
                "{what} ends with the transaction"
            );
        }
        db.close().await;
    }
}

/// SQLite: an immediate transaction takes the write lock when it begins, a deferred one with its first write.
#[tokio::test]
async fn an_immediate_transaction_locks_when_it_begins() {
    let file = File::new("immediate");
    let db = Db::connect_with(ConnectOptions::new(file.url()).max_connections(1))
        .await
        .unwrap();
    let log = statements(&db);
    db.begin_with(TxOptions::new().immediate().eager())
        .await
        .unwrap()
        .commit()
        .await
        .unwrap();
    db.begin_with(TxOptions::new().deferred().eager())
        .await
        .unwrap()
        .commit()
        .await
        .unwrap();
    let begins: Vec<_> = log
        .all()
        .into_iter()
        .filter(|s| s.starts_with("BEGIN"))
        .collect();
    assert_eq!(begins, ["BEGIN IMMEDIATE", "BEGIN"]);
    db.close().await;
}

/// `immediate` adds to the options before it.
#[tokio::test]
async fn an_immediate_transaction_keeps_its_other_options() {
    for db in dbs("own_tx_immediate").await {
        let options = TxOptions::new()
            .isolation(Isolation::Serializable)
            .immediate();
        let tx = db.begin_with(options).await;
        if db.dialect() == Dialect::Sqlite {
            let refused = tx.map(drop).unwrap_err();
            assert!(
                matches!(refused, Error::TransactionIsolation(_)),
                "{refused:?}"
            );
        } else {
            let tx = tx.unwrap();
            let level = raw::query::<(String,)>("SHOW transaction_isolation")
                .one()
                .on(&tx)
                .await;
            assert_eq!(level.unwrap().0, "serializable");
        }
    }
}

/// SQLite reads what others did not commit only through a cache they share.
#[tokio::test]
async fn reading_uncommitted_rows_needs_a_shared_cache() {
    let db = common::sqlite().await;
    let options = TxOptions::new().isolation(Isolation::ReadUncommitted);
    let refused = db.begin_with(options).await.map(drop).unwrap_err();
    assert!(
        refused.to_string().contains("enable the shared-cache mode"),
        "{refused}"
    );
}

/// A block in a transaction is a savepoint: it takes no option of a whole transaction.
#[tokio::test]
async fn a_nested_block_takes_no_session_option() {
    use std::time::Duration;
    for db in dbs("own_tx_nested_options").await {
        let new = TxOptions::new;
        for options in [
            new().read_only(),
            new().deferrable(),
            new().lock_timeout(Duration::from_secs(1)),
            new().statement_timeout(Duration::from_secs(1)),
            new().retry(loco_orm::Retry::times(2)),
        ] {
            let nested = options.clone();
            let refused: Error = db
                .transaction(async |_| {
                    loco_orm::transaction_with(nested, async |_| Ok::<_, Error>(())).await
                })
                .await
                .unwrap_err();
            assert!(
                refused
                    .to_string()
                    .contains("a nested transaction block takes no"),
                "{options:?}: {refused}"
            );
        }
    }
}

/// Rails `HashConfig#inspect` shows no secret: neither do these, nor what is said of a URL that does not parse.
#[test]
fn no_debug_and_no_error_shows_a_password() {
    use loco_orm::crypto::{Digest, Key};
    use loco_orm::database_url::{DatabaseConfigs, DatabaseUrl, DbConsoleOptions};
    use loco_orm::migrate::DbConfig;
    use loco_orm::structure::{StructureDump, StructureLoad};

    let secret = "s3cret";
    let url = "postgres://me:s3cret@db/app?sslpassword=s3cret&sslmode=require";
    let env = vec![("PGPASSWORD".to_owned(), secret.to_owned())];
    let configs = DatabaseConfigs::new().env_url("production", url).unwrap();
    let config = configs.configurations().remove(0);
    let console = config
        .dbconsole(&DbConsoleOptions {
            include_password: true,
            ..DbConsoleOptions::default()
        })
        .unwrap();
    assert_eq!(console.env("PGPASSWORD"), Some(secret));
    let shown = [
        format!("{:?}", DatabaseUrl::parse(url).unwrap()),
        format!("{configs:?}"),
        format!("{console:?}"),
        format!("{:?}", DbConfig::primary(url)),
        format!(
            "{:?}",
            StructureDump {
                env: env.clone(),
                ..StructureDump::default()
            }
        ),
        format!(
            "{:?}",
            StructureLoad {
                env,
                ..StructureLoad::default()
            }
        ),
        format!(
            "{:?}",
            Key::derive_from_with(secret, secret, Digest::Sha256)
        ),
        format!("{:?}", Key::new(b"s3cret".to_vec())),
    ];
    for shown in shown {
        assert!(!shown.contains(secret), "{shown}");
        assert!(!shown.contains("115, 51, 99"), "{shown}");
    }
    for wrong in [
        "me:s3cret@db/app",
        "postgres://me:s3cret/more@db/app",
        "postgres://me:x@db:s3cret/app",
        "postgres://me:x@[s3cret",
    ] {
        let said = DatabaseUrl::parse(wrong).unwrap_err().to_string();
        assert!(!said.contains(secret), "{wrong}: {said}");
    }
    // A URL without a path names no database: what is left is the credentials.
    assert_eq!(DbConfig::primary("postgres://me:s3cret@db").database(), "");
    assert_eq!(DbConfig::primary(url).database(), "app");
}

/// Without `standard_conforming_strings` a backslash in a value would end its text early.
#[tokio::test]
async fn the_setting_that_quoting_relies_on_stays_on() {
    let Some(options) = targets("own_opt_quoting").await.pop() else {
        return;
    };
    if options.database_exists().is_ok() {
        return;
    }
    let connect = |name: &str, value| {
        Db::connect_with(options.clone().session_variable(name.to_owned(), value))
    };
    for (name, value) in [
        ("standard_conforming_strings", SessionValue::Off),
        ("Standard_Conforming_Strings", SessionValue::text("0")),
        // The default of the user or the database may be off.
        ("standard_conforming_strings", SessionValue::Default),
    ] {
        let error = connect(name, value).await.unwrap_err();
        assert!(error.to_string().contains("must stay on"), "{error}");
    }
    let db = connect("standard_conforming_strings", SessionValue::On)
        .await
        .unwrap();
    assert_eq!(show(&db, "standard_conforming_strings").await, "on");
}
