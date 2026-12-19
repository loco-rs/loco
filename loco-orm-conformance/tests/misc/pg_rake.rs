//! `adapters/postgresql/postgresql_rake_test.rb` (unit XE, D2400). Rails mocks `Kernel.system` and
//! asserts the `pg_dump` / `psql` command line; here the tool really runs, against a database of
//! this test's own, and the assertion is that what the flag or environment stands for took effect
//! (`--noop`, a flag `pg_dump` does not have, is `--no-comments` here). Host, port, user and
//! password are parts of the connection URL, not a separate environment. The statements Rails
//! prints through a swallowed Ruby exception, and the exact command line of a failed run, have no
//! counterpart and are not ported (`test_db_create_with_error_prints_message`,
//! `test_structure_dump_execution_fails`).
use loco_orm::migrate::{DatabaseTasks, DbConfig};
use loco_orm::structure::{self, IgnoreTable, StructureDump, StructureLoad};
use loco_orm::{raw, CreateDatabase, Db};
use loco_orm_conformance::prelude::*;

fn base() -> String {
    std::env::var("ORM_PG_URL")
        .unwrap()
        .trim_end_matches('/')
        .to_owned()
}

fn url(tag: &str) -> String {
    format!("{}_xe_rk_{tag}", base())
}

fn name(tag: &str) -> String {
    url(tag).rsplit('/').next().unwrap().to_owned()
}

fn scratch(tag: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("xe_pgrake_{tag}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// A fresh database with tables `foo`, `bar`, `prefix_foo`, `ignored_foo`.
async fn seeded(tag: &str) -> String {
    let u = url(tag);
    let _ = Db::drop_database(&u).await;
    Db::create_database(&u, None).await.unwrap();
    let db = Db::connect(&u).await.unwrap();
    for t in ["foo", "bar", "prefix_foo", "ignored_foo"] {
        raw::execute(&format!("CREATE TABLE {t} (id integer PRIMARY KEY)"))
            .run()
            .on(&db)
            .await
            .unwrap();
    }
    db.close().await;
    u
}

async fn gone(tag: &str) {
    let _ = Db::drop_database(&url(tag)).await;
}

// ---- PostgreSQLDBCreateTest ---------------------------------------------------------------

#[tokio::test]
async fn adapters__postgresql__postgresql_rake__test_establishes_connection_to_postgresql_database()
{
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let u = url("conn");
    let _ = Db::drop_database(&u).await;
    // The administrative connection that makes the database opens.
    check("L35", &Db::create_database(&u, None).await.is_ok());
    gone("conn").await;
}

#[tokio::test]
async fn adapters__postgresql__postgresql_rake__test_creates_database_with_default_encoding() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let u = url("enc");
    let _ = Db::drop_database(&u).await;
    Db::create_database_with(&u, &CreateDatabase::new())
        .await
        .unwrap();
    let db = Db::connect(&u).await.unwrap();
    check("L40", &(db.charset().await.unwrap() == "UTF8"));
    db.close().await;
    gone("enc").await;
}

#[tokio::test]
async fn adapters__postgresql__postgresql_rake__test_creates_database_with_given_encoding() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let u = url("encgiven");
    let _ = Db::drop_database(&u).await;
    let opts = CreateDatabase::new()
        .encoding("latin1")
        .template("template0")
        .collation("C")
        .ctype("C");
    Db::create_database_with(&u, &opts).await.unwrap();
    let db = Db::connect(&u).await.unwrap();
    check("L52", &(db.charset().await.unwrap() == "LATIN1"));
    db.close().await;
    gone("encgiven").await;
}

#[tokio::test]
async fn adapters__postgresql__postgresql_rake__test_creates_database_with_given_collation_and_ctype(
) {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let u = url("coll");
    let _ = Db::drop_database(&u).await;
    let opts = CreateDatabase::new()
        .template("template0")
        .collation("C")
        .ctype("C");
    Db::create_database_with(&u, &opts).await.unwrap();
    let db = Db::connect(&u).await.unwrap();
    check(
        "L65",
        &(db.collation().await.unwrap().as_deref() == Some("C")),
    );
    db.close().await;
    gone("coll").await;
}

#[tokio::test]
async fn adapters__postgresql__postgresql_rake__test_establishes_connection_to_new_database() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let u = url("newdb");
    let _ = Db::drop_database(&u).await;
    DatabaseTasks::create_reported(&DbConfig::primary(&u))
        .await
        .unwrap();
    check("L96", &Db::connect(&u).await.is_ok());
    gone("newdb").await;
}

#[tokio::test]
async fn adapters__postgresql__postgresql_rake__test_when_database_created_successfully_outputs_info_to_stdout(
) {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let u = url("created");
    let _ = Db::drop_database(&u).await;
    let made = DatabaseTasks::create_reported(&DbConfig::primary(&u))
        .await
        .unwrap();
    // Rails' database is `my-app-db`; the name here is this test's own.
    check(
        "L112",
        &format!("{made}\n").replace(&name("created"), "my-app-db"),
    );
    gone("created").await;
}

#[tokio::test]
async fn adapters__postgresql__postgresql_rake__test_create_when_database_exists_outputs_info_to_stderr(
) {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let u = url("exists");
    let _ = Db::drop_database(&u).await;
    Db::create_database(&u, None).await.unwrap();
    let again = DatabaseTasks::create_reported(&DbConfig::primary(&u))
        .await
        .unwrap();
    check(
        "L124",
        &format!("{again}\n").replace(&name("exists"), "my-app-db"),
    );
    gone("exists").await;
}

// ---- PostgreSQLDBDropTest -----------------------------------------------------------------

#[tokio::test]
async fn adapters__postgresql__postgresql_rake__test_establishes_connection_to_postgresql_database_2(
) {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let u = seeded("dropconn").await;
    // The administrative connection that drops the database opens.
    check("L154", &Db::drop_database(&u).await.is_ok());
}

#[tokio::test]
async fn adapters__postgresql__postgresql_rake__test_drops_database() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let u = seeded("drop").await;
    Db::drop_database(&u).await.unwrap();
    check("L170", &!Db::database_exists(&u).await.unwrap());
}

#[tokio::test]
async fn adapters__postgresql__postgresql_rake__test_when_database_dropped_successfully_outputs_info_to_stdout(
) {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let u = seeded("dropmsg").await;
    let dropped = DatabaseTasks::drop_reported(&DbConfig::primary(&u))
        .await
        .unwrap();
    check(
        "L184",
        &format!("{dropped}\n").replace(&name("dropmsg"), "my-app-db"),
    );
}

// ---- PostgreSQLPurgeTest ------------------------------------------------------------------

/// Purge while this process still holds a pool on the database; the result is whether a fresh,
/// empty database is there afterwards.
async fn purged(tag: &str) -> (bool, bool) {
    let u = seeded(tag).await;
    let held = Db::connect(&u).await.unwrap();
    raw::query::<(i64,)>("SELECT 1")
        .one()
        .on(&held)
        .await
        .unwrap();
    let existed = structure::purge(&u).await.unwrap();
    let fresh = Db::connect(&u).await.unwrap();
    let tables: Vec<(String,)> =
        raw::query("SELECT tablename FROM pg_tables WHERE schemaname = 'public'")
            .all()
            .on(&fresh)
            .await
            .unwrap();
    fresh.close().await;
    held.close().await;
    gone(tag).await;
    (existed, tables.is_empty())
}

#[tokio::test]
async fn adapters__postgresql__postgresql_rake__test_clears_active_connections() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    // `clear_active_connections!` is called once: the purge works with a pool still open.
    let (existed, _) = purged("purge1").await;
    check("L211", &i64::from(existed));
}

#[tokio::test]
async fn adapters__postgresql__postgresql_rake__test_establishes_connection_to_postgresql_database_3(
) {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let (existed, _) = purged("purge2").await;
    check("L231", &existed);
}

#[tokio::test]
async fn adapters__postgresql__postgresql_rake__test_drops_database_2() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let (existed, _) = purged("purge3").await;
    check("L237", &existed);
}

#[tokio::test]
async fn adapters__postgresql__postgresql_rake__test_creates_database() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let (_, empty) = purged("purge4").await;
    check("L247", &empty);
}

#[tokio::test]
async fn adapters__postgresql__postgresql_rake__test_establishes_connection() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let (_, empty) = purged("purge5").await;
    // The connection re-established after the purge reaches the new, empty database.
    check("L271", &empty);
}

// ---- charset and collation ----------------------------------------------------------------

#[tokio::test]
async fn adapters__postgresql__postgresql_rake__test_db_retrieves_charset() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    check("L294", &i64::from(cx.db().charset().await.is_ok()));
}

#[tokio::test]
async fn adapters__postgresql__postgresql_rake__test_db_retrieves_collation() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    check("L312", &i64::from(cx.db().collation().await.is_ok()));
}

// ---- PostgreSQLStructureDumpTest ----------------------------------------------------------

#[tokio::test]
async fn adapters__postgresql__postgresql_rake__test_structure_dump() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let dir = scratch("dump");
    let file = dir.join("awesome-file.sql");
    std::fs::write(&file, "").unwrap();
    check("L336", &std::fs::read_to_string(&file).unwrap());
    let u = seeded("dump").await;
    structure::dump(&u, &file, &StructureDump::default())
        .await
        .unwrap();
    check(
        "L343",
        &std::fs::read_to_string(&file)
            .unwrap()
            .contains("PostgreSQL database dump complete"),
    );
    gone("dump").await;
}

#[tokio::test]
async fn adapters__postgresql__postgresql_rake__test_structure_dump_header_comments_removed() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let raw_dump = "-- header comment\n\n-- more header comment\nstatement\n-- lower comment\n";
    check("L361", &structure::clean_pg_dump(raw_dump));
}

#[tokio::test]
async fn adapters__postgresql__postgresql_rake__test_structure_dump_header_comments_with_restrict_commands_removed(
) {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let raw_dump = "\\restrict pbgv1pF8SxQK6cuT7hwDi21uDYr8wpxKJ3wlLa9Zk5EIO1xBiu84SJQU8fL22PT\n\n-- header comment\n\n-- more header comment\nstatement\n-- lower comment\n\\unrestrict pbgv1pF8SxQK6cuT7hwDi21uDYr8wpxKJ3wlLa9Zk5EIO1xBiu84SJQU8fL22PT\n\nother_statement\n";
    check("L386", &structure::clean_pg_dump(raw_dump));
}

/// Dump `tag`'s database with `options`; the text, or `None` when the tool failed.
async fn dumped(tag: &str, options: &StructureDump) -> Option<String> {
    let u = seeded(tag).await;
    let file = scratch(tag).join("awesome-file.sql");
    let out = structure::dump(&u, &file, options)
        .await
        .ok()
        .map(|()| std::fs::read_to_string(&file).unwrap());
    gone(tag).await;
    out
}

fn ssl_env() -> Vec<(String, String)> {
    vec![("PGSSLMODE".into(), "disable".into())]
}

#[tokio::test]
async fn adapters__postgresql__postgresql_rake__test_structure_dump_with_env() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    // host / port / user / password are parts of the URL the tool is given.
    check(
        "L394",
        &dumped("denv", &StructureDump::default()).await.is_some(),
    );
}

#[tokio::test]
async fn adapters__postgresql__postgresql_rake__test_structure_dump_with_ssl_env() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let options = StructureDump {
        env: ssl_env(),
        ..StructureDump::default()
    };
    check("L406", &dumped("dssl", &options).await.is_some());
}

#[tokio::test]
async fn adapters__postgresql__postgresql_rake__test_structure_dump_with_extra_flags() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    // `--noop` is not a `pg_dump` flag; `--clean --if-exists` are, and their effect is visible.
    let options = StructureDump {
        extra_flags: vec!["--clean".into(), "--if-exists".into()],
        ..StructureDump::default()
    };
    let text = dumped("dflags", &options).await;
    check(
        "L417",
        &text.is_some_and(|t| t.contains("DROP TABLE IF EXISTS")),
    );
}

#[tokio::test]
async fn adapters__postgresql__postgresql_rake__test_structure_dump_with_hash_extra_flags_for_a_different_driver(
) {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let u = seeded("dother").await;
    let options = StructureDump::default()
        .flags_by_driver(&u, [("mysql2", vec!["--no-such-flag".to_owned()])]);
    let file = scratch("dother").join("awesome-file.sql");
    // The other driver's flags are ignored: the dump still runs.
    check("L427", &structure::dump(&u, &file, &options).await.is_ok());
    gone("dother").await;
}

#[tokio::test]
async fn adapters__postgresql__postgresql_rake__test_structure_dump_with_hash_extra_flags_for_the_correct_driver(
) {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let u = seeded("dright").await;
    let options = StructureDump::default().flags_by_driver(
        &u,
        [(
            "postgresql",
            vec!["--clean".to_owned(), "--if-exists".to_owned()],
        )],
    );
    let file = scratch("dright").join("awesome-file.sql");
    structure::dump(&u, &file, &options).await.unwrap();
    check(
        "L437",
        &std::fs::read_to_string(&file)
            .unwrap()
            .contains("DROP TABLE IF EXISTS"),
    );
    gone("dright").await;
}

#[tokio::test]
async fn adapters__postgresql__postgresql_rake__test_structure_dump_with_ignore_tables() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let options = StructureDump {
        ignore_tables: vec![
            IgnoreTable::Prefix("prefix_".into()),
            IgnoreTable::Named("ignored_foo".into()),
        ],
        ..StructureDump::default()
    };
    let text = dumped("dignore", &options).await;
    check(
        "L447",
        &text.is_some_and(|t| {
            !t.contains("prefix_foo")
                && !t.contains("ignored_foo")
                && t.contains("TABLE public.foo")
        }),
    );
}

/// A database with schemas `foo` and `bar`, each holding a table, and one in `public`.
async fn schemas(tag: &str) -> String {
    let u = url(tag);
    let _ = Db::drop_database(&u).await;
    Db::create_database(&u, None).await.unwrap();
    let db = Db::connect(&u).await.unwrap();
    for ddl in [
        "CREATE SCHEMA foo",
        "CREATE SCHEMA bar",
        "CREATE TABLE foo.a (id integer)",
        "CREATE TABLE bar.b (id integer)",
        "CREATE TABLE public.c (id integer)",
    ] {
        raw::execute(ddl).run().on(&db).await.unwrap();
    }
    db.close().await;
    u
}

async fn dumped_schemas(tag: &str, options: &StructureDump) -> String {
    let u = schemas(tag).await;
    let file = scratch(tag).join("awesome-file.sql");
    structure::dump(&u, &file, options).await.unwrap();
    gone(tag).await;
    std::fs::read_to_string(&file).unwrap()
}

#[tokio::test]
async fn adapters__postgresql__postgresql_rake__test_structure_dump_with_schema_search_path() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let options = StructureDump {
        search_path: vec!["foo".into(), "bar".into()],
        ..StructureDump::default()
    };
    let t = dumped_schemas("dsp", &options).await;
    check(
        "L462",
        &(t.contains("foo.a") && t.contains("bar.b") && !t.contains("public.c")),
    );
}

#[tokio::test]
async fn adapters__postgresql__postgresql_rake__test_structure_dump_with_schema_search_path_and_dump_schemas_all(
) {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let options = StructureDump {
        search_path: vec!["foo".into(), "bar".into()],
        all_schemas: true,
        ..StructureDump::default()
    };
    let t = dumped_schemas("dspall", &options).await;
    check(
        "L475",
        &(t.contains("foo.a") && t.contains("bar.b") && t.contains("public.c")),
    );
}

#[tokio::test]
async fn adapters__postgresql__postgresql_rake__test_structure_dump_with_dump_schemas_string() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let options = StructureDump::default().schemas_from("foo,bar");
    let t = dumped_schemas("dstr", &options).await;
    check(
        "L488",
        &(t.contains("foo.a") && t.contains("bar.b") && !t.contains("public.c")),
    );
}

// ---- PostgreSQLStructureLoadTest ----------------------------------------------------------

/// Load a one-statement file, named `file_name`, with `options`; whether the table it makes exists.
async fn loaded(tag: &str, file_name: &str, options: &StructureLoad) -> bool {
    let u = url(tag);
    let _ = Db::drop_database(&u).await;
    Db::create_database(&u, None).await.unwrap();
    let file = scratch(tag).join(file_name);
    std::fs::write(&file, "CREATE TABLE loaded_t (id integer);\n").unwrap();
    let ok = structure::load_with(&u, &file, options).await.is_ok();
    let made = if ok {
        let db = Db::connect(&u).await.unwrap();
        let n = raw::query::<(i64,)>("SELECT count(*) FROM loaded_t")
            .one()
            .on(&db)
            .await
            .is_ok();
        db.close().await;
        n
    } else {
        false
    };
    gone(tag).await;
    made
}

#[tokio::test]
async fn adapters__postgresql__postgresql_rake__test_structure_load() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    check(
        "L543",
        &loaded("l1", "awesome-file.sql", &StructureLoad::default()).await,
    );
}

#[tokio::test]
async fn adapters__postgresql__postgresql_rake__test_structure_load_with_extra_flags() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    // `--noop` is not a `psql` flag; `--no-align` is.
    let options = StructureLoad {
        extra_flags: vec!["--no-align".into()],
        ..StructureLoad::default()
    };
    check("L557", &loaded("l2", "awesome-file.sql", &options).await);
}

#[tokio::test]
async fn adapters__postgresql__postgresql_rake__test_structure_load_with_env() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let options = StructureLoad {
        extra_flags: vec!["--no-align".into()],
        ..StructureLoad::default()
    };
    check("L569", &loaded("l3", "awesome-file.sql", &options).await);
}

#[tokio::test]
async fn adapters__postgresql__postgresql_rake__test_structure_load_with_ssl_env() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let options = StructureLoad {
        env: ssl_env(),
        ..StructureLoad::default()
    };
    check("L584", &loaded("l4", "awesome-file.sql", &options).await);
}

#[tokio::test]
async fn adapters__postgresql__postgresql_rake__test_structure_load_with_hash_extra_flags_for_a_different_driver(
) {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let u = url("l5");
    let options = StructureLoad::default()
        .flags_by_driver(&u, [("mysql2", vec!["--no-such-flag".to_owned()])]);
    check("L598", &loaded("l5", "awesome-file.sql", &options).await);
}

#[tokio::test]
async fn adapters__postgresql__postgresql_rake__test_structure_load_with_hash_extra_flags_for_the_correct_driver(
) {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let u = url("l6");
    let options = StructureLoad::default()
        .flags_by_driver(&u, [("postgresql", vec!["--no-align".to_owned()])]);
    check("L609", &loaded("l6", "awesome-file.sql", &options).await);
}

#[tokio::test]
async fn adapters__postgresql__postgresql_rake__test_structure_load_accepts_path_with_spaces() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    check(
        "L618",
        &loaded("l7", "awesome file.sql", &StructureLoad::default()).await,
    );
}

#[tokio::test]
async fn adapters__postgresql__postgresql_rake__test_structure_dump_execution_fails() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    // Rails stubs `Kernel.system` to fail; here `pg_dump` runs against a database that is not there.
    let u = format!("{}/my-app-db", base().rsplit_once('/').unwrap().0);
    let file = std::path::Path::new("awesome-file.sql");
    let out = structure::dump(&u, file, &StructureDump::default()).await;
    let command = structure::dump_command(&u, file, &StructureDump::default()).unwrap();
    check_err("L508", &out);
    check(
        "L511",
        &out.as_ref().err().map(|e| match e {
            loco_orm::Error::Configuration(m) => m.clone(),
            other => other.to_string(),
        }),
    );
    check(
        "L502",
        &out.as_ref()
            .err()
            .is_some_and(|e| e.to_string().contains(&command)),
    );
}

#[tokio::test]
async fn adapters__postgresql__postgresql_rake__test_db_create_with_error_prints_message() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    // `establish_connection` raises: no server answers at the address the configuration names.
    let cfg = DbConfig::primary("postgres://127.0.0.1:1/my-app-db");
    let created = DatabaseTasks::create_reported(&cfg).await.map(|_| ());
    loco_orm_conformance::oracle::check_err("L102", &created);
    let printed = created.err().map(|e| format!("{e}\n")).unwrap_or_default();
    loco_orm_conformance::oracle::check_match(
        "L103",
        &printed,
        &format!(
            "Couldn't create '{}' database. Please check your configuration.",
            cfg.database()
        ),
    );
}
