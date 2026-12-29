//! `adapters/postgresql/postgresql_rake_test.rb` (unit XE, D2400). Rails mocks `Kernel.system` and
//! asserts the `pg_dump` / `psql` command line: here a `pg_dump` / `psql` of the test's own, first in the
//! `PATH` of the command, writes down the arguments and the environment it gets ([`Tool`]). Rails mocks
//! `establish_connection` and the connection's `create_database`: here a relay in front of the server
//! writes down the database each connection opens and the statements it sends ([`Relay`]).
use loco_orm::migrate::{DatabaseTasks, DbConfig};
use loco_orm::structure::{self, IgnoreTable, StructureDump, StructureLoad};
use loco_orm::{raw, CreateOptions, Db};
use loco_orm_conformance::oracle::Dialect as OracleDialect;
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

/// `my-app-db`, the database of Rails' `@configuration`, which names no host.
const APP: &str = "postgres:///my-app-db";

/// The `Kernel.system` Rails mocks: a `pg_dump` or `psql` that only writes down how it was called.
struct Tool {
    dir: std::path::PathBuf,
}

impl Tool {
    fn new(tag: &str, tool: &str) -> Self {
        use std::os::unix::fs::PermissionsExt;
        let dir = scratch(&format!("{tag}_bin"));
        let script = dir.join(tool);
        let text = format!(
            "#!/bin/sh\n{{ env | grep '^PG' | sort; echo --; for a in \"$@\"; do echo \"$a\"; done; }} > '{}'\n",
            dir.join("called").display()
        );
        std::fs::write(&script, text).unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        Self { dir }
    }

    /// The environment that makes the command find this tool.
    fn env(&self) -> Vec<(String, String)> {
        let path = format!("{}:/usr/bin:/bin", self.dir.display());
        vec![("PATH".into(), path)]
    }

    /// The `PG..` variables the command was given (not those the test process has itself) and its arguments.
    fn called(&self) -> (Vec<String>, Vec<String>) {
        let text = std::fs::read_to_string(self.dir.join("called")).unwrap();
        let (env, args) = text.split_once("--\n").unwrap();
        let own = |line: &&str| {
            let (name, value) = line.split_once('=').unwrap();
            std::env::var(name).as_deref() != Ok(value)
        };
        (
            env.lines().filter(own).map(str::to_owned).collect(),
            args.lines().map(str::to_owned).collect(),
        )
    }
}

fn strings(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| (*s).to_owned()).collect()
}

/// `structure_dump(url, "awesome-file.sql")` with `options`: whether `pg_dump` was run as
/// `[env, "pg_dump", "--schema-only", "--no-privileges", "--no-owner", "--file", @filename, *flags, "my-app-db"]`.
async fn dumps_with(
    tag: &str,
    url: &str,
    options: StructureDump,
    env: &[&str],
    flags: &[&str],
) -> bool {
    let tool = Tool::new(tag, "pg_dump");
    let file = scratch(tag).join("awesome-file.sql");
    std::fs::write(&file, "").unwrap();
    let options = StructureDump {
        env: tool.env(),
        ..options
    };
    structure::dump(url, &file, &options).await.unwrap();
    let file = file.display().to_string();
    let mut args = strings(&[
        "--schema-only",
        "--no-privileges",
        "--no-owner",
        "--file",
        &file,
    ]);
    args.extend(strings(flags));
    args.push("my-app-db".to_owned());
    tool.called() == (strings(env), args)
}

/// `structure_load(url, file_name)` with `options`: the environment and the arguments `psql` was run with.
async fn loads_with(
    tag: &str,
    url: &str,
    file_name: &str,
    options: StructureLoad,
) -> (Vec<String>, Vec<String>) {
    let tool = Tool::new(tag, "psql");
    let options = StructureLoad {
        env: tool.env(),
        ..options
    };
    structure::load_with(url, std::path::Path::new(file_name), &options)
        .await
        .unwrap();
    tool.called()
}

/// `["psql", "--set", "ON_ERROR_STOP=1", "--quiet", "--no-psqlrc", "--output", File::NULL, *flags, "--file", filename,
/// database]` in the short options loco-orm writes. What `psql` prints is read and dropped, so it needs no `--output`.
fn psql_args(file_name: &str, flags: &[&str], database: &str) -> Vec<String> {
    let mut args = strings(&["--set", "ON_ERROR_STOP=1", "--quiet", "--no-psqlrc"]);
    args.extend(strings(&["--output", "/dev/null"]));
    args.extend(strings(flags));
    args.extend(strings(&["--file", file_name, database]));
    args
}

/// A relay in front of the server that keeps what each connection sends.
struct Relay {
    port: u16,
    sent: std::sync::Arc<std::sync::Mutex<Vec<Vec<u8>>>>,
}

impl Relay {
    async fn new() -> Self {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let sent = std::sync::Arc::new(std::sync::Mutex::new(Vec::<Vec<u8>>::new()));
        let log = std::sync::Arc::clone(&sent);
        let server = host();
        tokio::spawn(async move {
            while let Ok((client, _)) = listener.accept().await {
                let server = tokio::net::TcpStream::connect(&server).await.unwrap();
                let at = {
                    let mut log = log.lock().unwrap();
                    log.push(Vec::new());
                    log.len() - 1
                };
                let log = std::sync::Arc::clone(&log);
                let (mut from_client, mut to_client) = client.into_split();
                let (mut from_server, mut to_server) = server.into_split();
                tokio::spawn(async move {
                    let _ = tokio::io::copy(&mut from_server, &mut to_client).await;
                });
                tokio::spawn(async move {
                    let mut buffer = [0; 4096];
                    while let Ok(n) = from_client.read(&mut buffer).await {
                        if n == 0 || to_server.write_all(&buffer[..n]).await.is_err() {
                            break;
                        }
                        log.lock().unwrap()[at].extend_from_slice(&buffer[..n]);
                    }
                });
            }
        });
        Self { port, sent }
    }

    /// `url(tag)` through the relay, unencrypted.
    fn url(&self, tag: &str) -> String {
        let url = url(tag);
        let (user, _) = url.split_once('@').unwrap();
        format!(
            "{user}@127.0.0.1:{}/{}?sslmode=disable",
            self.port,
            name(tag)
        )
    }

    /// The database each connection opened, in order: `establish_connection`'s `database:`.
    fn databases(&self) -> Vec<String> {
        let marker = b"\0database\0";
        self.sent
            .lock()
            .unwrap()
            .iter()
            .map(|sent| {
                let at = sent
                    .windows(marker.len())
                    .position(|w| w == marker)
                    .unwrap();
                let name = sent[at + marker.len()..].split(|b| *b == 0).next().unwrap();
                String::from_utf8_lossy(name).into_owned()
            })
            .collect()
    }

    /// How many connections sent `statement`.
    fn times(&self, statement: &str) -> usize {
        let sent = self.sent.lock().unwrap();
        sent.iter()
            .filter(|sent| String::from_utf8_lossy(sent).contains(statement))
            .count()
    }

    /// Whether a connection sent `statement`.
    fn saw(&self, statement: &str) -> bool {
        let sent = self.sent.lock().unwrap();
        sent.iter()
            .any(|sent| String::from_utf8_lossy(sent).contains(statement))
    }
}

/// `host:port` of the test server.
fn host() -> String {
    let base = base();
    let (_, rest) = base.split_once('@').unwrap();
    let host = rest.split('/').next().unwrap();
    if host.contains(':') {
        host.to_owned()
    } else {
        format!("{host}:5432")
    }
}

// ---- PostgreSQLDBCreateTest ---------------------------------------------------------------

#[tokio::test]
async fn adapters__postgresql__postgresql_rake__test_establishes_connection_to_postgresql_database()
{
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let _ = Db::drop_database(&url("conn")).await;
    let relay = Relay::new().await;
    let u = relay.url("conn");
    DatabaseTasks::create_reported(&DbConfig::primary(&u))
        .await
        .unwrap();
    // `establish_connection(database: "postgres")`, then `establish_connection(db_config)`: the task opens the first.
    // The second is the known gap: loco-orm keeps no connection of its own, so the task connects the process to nothing.
    assert!(relay.databases() == ["postgres"]);
    gone("conn").await;
    let _ = known_gap(OracleDialect::current(), "task-connects-process");
}

#[tokio::test]
async fn adapters__postgresql__postgresql_rake__test_creates_database_with_default_encoding() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let _ = Db::drop_database(&url("enc")).await;
    let relay = Relay::new().await;
    DatabaseTasks::create_reported(&DbConfig::primary(&relay.url("enc")))
        .await
        .unwrap();
    // `create_database("my-app-db", encoding: "utf8")`
    let statement = format!("CREATE DATABASE \"{}\" WITH ENCODING='UTF8'", name("enc"));
    check("L40", &relay.saw(&statement));
    gone("enc").await;
}

/// Whether `DatabaseTasks.create` of a configuration with `options` sends `statement`. The server may refuse it, as
/// one without the locale does.
async fn sent_by_create(tag: &str, options: CreateOptions, statement: &str) -> bool {
    let _ = Db::drop_database(&url(tag)).await;
    let relay = Relay::new().await;
    let config = DbConfig::primary(&relay.url(tag)).create_options(options);
    let _ = DatabaseTasks::create_reported(&config).await;
    gone(tag).await;
    relay.saw(statement)
}

#[tokio::test]
async fn adapters__postgresql__postgresql_rake__test_creates_database_with_given_encoding() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let options = CreateOptions {
        encoding: Some("latin1".to_owned()),
        ..CreateOptions::default()
    };
    let statement = format!(
        "CREATE DATABASE \"{}\" WITH ENCODING='latin1'",
        name("encgiven")
    );
    check(
        "L52",
        &sent_by_create("encgiven", options, &statement).await,
    );
}

#[tokio::test]
async fn adapters__postgresql__postgresql_rake__test_creates_database_with_given_collation_and_ctype(
) {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let japanese = || Some("ja_JP.UTF8".to_owned());
    let options = CreateOptions {
        collation: japanese(),
        ctype: japanese(),
        ..CreateOptions::default()
    };
    // `template0` is the one template that may have another locale.
    let statement = format!(
        "CREATE DATABASE \"{}\" WITH ENCODING='UTF8' TEMPLATE=\"template0\" LC_COLLATE='ja_JP.UTF8' LC_CTYPE='ja_JP.UTF8'",
        name("coll")
    );
    check("L65", &sent_by_create("coll", options, &statement).await);
}

#[tokio::test]
async fn adapters__postgresql__postgresql_rake__test_establishes_connection_to_new_database() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let _ = Db::drop_database(&url("newdb")).await;
    let relay = Relay::new().await;
    let u = relay.url("newdb");
    DatabaseTasks::create_reported(&DbConfig::primary(&u))
        .await
        .unwrap();
    // Rails' task then connects the process to the new database, which is what the test asks. This task connects the
    // process to nothing.
    assert!(relay.databases() == ["postgres"]);
    gone("newdb").await;
    let _ = known_gap(OracleDialect::current(), "task-connects-process");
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
    seeded("dropconn").await;
    let relay = Relay::new().await;
    DatabaseTasks::drop_reported(&DbConfig::primary(&relay.url("dropconn")))
        .await
        .unwrap();
    check("L154", &(relay.databases() == ["postgres"]));
}

#[tokio::test]
async fn adapters__postgresql__postgresql_rake__test_drops_database() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let u = seeded("drop").await;
    DatabaseTasks::drop_reported(&DbConfig::primary(&u))
        .await
        .unwrap();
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

/// `DatabaseTasks.purge` through a relay, while this process still holds a pool on the database: whether the
/// database is there afterwards, empty, and what the purge sent.
async fn purged(tag: &str) -> (bool, Relay) {
    let u = seeded(tag).await;
    let held = Db::connect(&u).await.unwrap();
    raw::query::<(i64,)>("SELECT 1")
        .one()
        .on(&held)
        .await
        .unwrap();
    let relay = Relay::new().await;
    DatabaseTasks::purge(&DbConfig::primary(&relay.url(tag)))
        .await
        .unwrap();
    let fresh = Db::connect(&url(tag)).await.unwrap();
    let tables: Vec<(String,)> =
        raw::query("SELECT tablename FROM pg_tables WHERE schemaname = 'public'")
            .all()
            .on(&fresh)
            .await
            .unwrap();
    fresh.close().await;
    held.close().await;
    gone(tag).await;
    (tables.is_empty(), relay)
}

#[tokio::test]
async fn adapters__postgresql__postgresql_rake__test_clears_active_connections() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    // `clear_active_connections!` is called once. A task here has no pool of the process to clear: it has the server
    // end every session of the database as it drops it, the one of the pool still open among them.
    let (purged, relay) = purged("purge1").await;
    let ended = relay.times(&format!(
        "DROP DATABASE IF EXISTS \"{}\" WITH (FORCE)",
        name("purge1")
    ));
    check("L211", &if purged { ended } else { 0 });
}

#[tokio::test]
async fn adapters__postgresql__postgresql_rake__test_establishes_connection_to_postgresql_database_3(
) {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    // Rails drops and creates over one connection to `postgres`; loco-orm opens it once for each. Rails' task then
    // connects the process to the database, which is what the test asks. This task connects the process to nothing.
    let (_, relay) = purged("purge2").await;
    assert!(relay.databases() == ["postgres", "postgres"]);
    let _ = known_gap(OracleDialect::current(), "task-connects-process");
}

#[tokio::test]
async fn adapters__postgresql__postgresql_rake__test_drops_database_2() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let (purged, relay) = purged("purge3").await;
    let statement = format!("DROP DATABASE IF EXISTS \"{}\"", name("purge3"));
    check("L237", &(purged && relay.saw(&statement)));
}

#[tokio::test]
async fn adapters__postgresql__postgresql_rake__test_creates_database() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    // `create_database("my-app-db", encoding: "utf8")`
    let (purged, relay) = purged("purge4").await;
    let statement = format!(
        "CREATE DATABASE \"{}\" WITH ENCODING='UTF8'",
        name("purge4")
    );
    check("L247", &(purged && relay.saw(&statement)));
}

#[tokio::test]
async fn adapters__postgresql__postgresql_rake__test_establishes_connection() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    // Rails drops and creates over one connection to `postgres`; loco-orm opens it once for each. Rails' task then
    // connects the process to the database, which is what the test asks. This task connects the process to nothing.
    let (_, relay) = purged("purge5").await;
    assert!(relay.databases() == ["postgres", "postgres"]);
    let _ = known_gap(OracleDialect::current(), "task-connects-process");
}

// ---- charset and collation ----------------------------------------------------------------

#[tokio::test]
async fn adapters__postgresql__postgresql_rake__test_db_retrieves_charset() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let (server,): (String,) = raw::query("SHOW server_encoding")
        .one()
        .on(cx.db())
        .await
        .unwrap();
    let answer = DatabaseTasks::charset(&DbConfig::primary(&base()))
        .await
        .unwrap();
    check("L294", &i64::from(answer == server));
}

#[tokio::test]
async fn adapters__postgresql__postgresql_rake__test_db_retrieves_collation() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let (server,): (String,) =
        raw::query("SELECT datcollate::text FROM pg_database WHERE datname = current_database()")
            .one()
            .on(cx.db())
            .await
            .unwrap();
    let answer = DatabaseTasks::collation(&DbConfig::primary(&base()))
        .await
        .unwrap();
    check("L312", &i64::from(answer == Some(server)));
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

/// `structure_dump` over a file that `pg_dump` is taken to have written, then the first `lines` lines of the file.
async fn first_lines_dumped(tag: &str, raw_dump: &str, lines: usize) -> String {
    let tool = Tool::new(tag, "pg_dump");
    let file = scratch(tag).join("awesome-file.sql");
    std::fs::write(&file, raw_dump).unwrap();
    let options = StructureDump {
        env: tool.env(),
        ..StructureDump::default()
    };
    structure::dump(APP, &file, &options).await.unwrap();
    let text = std::fs::read_to_string(&file).unwrap();
    text.split_inclusive('\n').take(lines).collect()
}

#[tokio::test]
async fn adapters__postgresql__postgresql_rake__test_structure_dump_header_comments_removed() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let raw_dump = "-- header comment\n\n-- more header comment\nstatement\n-- lower comment\n";
    check("L361", &first_lines_dumped("hdr", raw_dump, 2).await);
}

#[tokio::test]
async fn adapters__postgresql__postgresql_rake__test_structure_dump_header_comments_with_restrict_commands_removed(
) {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let raw_dump = "\\restrict pbgv1pF8SxQK6cuT7hwDi21uDYr8wpxKJ3wlLa9Zk5EIO1xBiu84SJQU8fL22PT\n\n-- header comment\n\n-- more header comment\nstatement\n-- lower comment\n\\unrestrict pbgv1pF8SxQK6cuT7hwDi21uDYr8wpxKJ3wlLa9Zk5EIO1xBiu84SJQU8fL22PT\n\nother_statement\n";
    check("L386", &first_lines_dumped("restrict", raw_dump, 3).await);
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

#[tokio::test]
async fn adapters__postgresql__postgresql_rake__test_structure_dump_with_env() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let env = [
        "PGHOST=my.server.tld",
        "PGPASSWORD=s3cr3t",
        "PGPORT=2345",
        "PGUSER=jane",
    ];
    let u = "postgres://jane:s3cr3t@my.server.tld:2345/my-app-db";
    let called = dumps_with("denv", u, StructureDump::default(), &env, &[]).await;
    check("L394", &called);
}

#[tokio::test]
async fn adapters__postgresql__postgresql_rake__test_structure_dump_with_ssl_env() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    // The `ssl..` keys of the configuration are the query of the URL.
    let env = [
        "PGSSLCERT=client.crt",
        "PGSSLKEY=client.key",
        "PGSSLMODE=verify-full",
        "PGSSLROOTCERT=root.crt",
    ];
    let u = "postgres:///my-app-db?sslmode=verify-full&sslcert=client.crt&sslkey=client.key&sslrootcert=root.crt";
    let called = dumps_with("dssl", u, StructureDump::default(), &env, &[]).await;
    check("L406", &called);
}

#[tokio::test]
async fn adapters__postgresql__postgresql_rake__test_structure_dump_with_extra_flags() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let options = StructureDump {
        extra_flags: strings(&["--noop"]),
        ..StructureDump::default()
    };
    let called = dumps_with("dflags", APP, options, &[], &["--noop"]).await;
    check("L417", &called);
}

#[tokio::test]
async fn adapters__postgresql__postgresql_rake__test_structure_dump_with_hash_extra_flags_for_a_different_driver(
) {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let options = StructureDump::default().flags_by_driver(APP, [("mysql2", strings(&["--noop"]))]);
    check("L427", &dumps_with("dother", APP, options, &[], &[]).await);
}

#[tokio::test]
async fn adapters__postgresql__postgresql_rake__test_structure_dump_with_hash_extra_flags_for_the_correct_driver(
) {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let options =
        StructureDump::default().flags_by_driver(APP, [("postgresql", strings(&["--noop"]))]);
    let called = dumps_with("dright", APP, options, &[], &["--noop"]).await;
    check("L437", &called);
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
    // Rails lists the tables a pattern matches (`-T prefix_foo`); loco-orm hands `pg_dump` the pattern
    // (`-T prefix_*`). The dump is the same.
    let flags = ["-T", "prefix_*", "-T", "ignored_foo"];
    let called = dumps_with("dignoreflags", APP, options.clone(), &[], &flags).await;
    let text = dumped("dignore", &options).await;
    check(
        "L447",
        &text.is_some_and(|t| {
            called
                && !t.contains("prefix_foo")
                && !t.contains("ignored_foo")
                && t.contains("TABLE public.foo ")
                && t.contains("TABLE public.bar ")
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
    let called = dumps_with("dsp", APP, options, &[], &["--schema=foo", "--schema=bar"]).await;
    check(
        "L462",
        &(called && t.contains("foo.a") && t.contains("bar.b") && !t.contains("public.c")),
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
    let called = dumps_with("dspall", APP, options, &[], &[]).await;
    check(
        "L475",
        &(called && t.contains("foo.a") && t.contains("bar.b") && t.contains("public.c")),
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
    let called = dumps_with("dstr", APP, options, &[], &["--schema=foo", "--schema=bar"]).await;
    check(
        "L488",
        &(called && t.contains("foo.a") && t.contains("bar.b") && !t.contains("public.c")),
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
    let called = loads_with("l1", APP, "awesome-file.sql", StructureLoad::default()).await;
    let expected = (Vec::new(), psql_args("awesome-file.sql", &[], "my-app-db"));
    let ran = loaded("l1", "awesome-file.sql", &StructureLoad::default()).await;
    check("L543", &(ran && called == expected));
}

#[tokio::test]
async fn adapters__postgresql__postgresql_rake__test_structure_load_with_extra_flags() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let options = StructureLoad {
        extra_flags: strings(&["--noop"]),
        ..StructureLoad::default()
    };
    let called = loads_with("l2", APP, "awesome-file.sql", options).await;
    let expected = (
        Vec::new(),
        psql_args("awesome-file.sql", &["--noop"], "my-app-db"),
    );
    check("L557", &(called == expected));
}

#[tokio::test]
async fn adapters__postgresql__postgresql_rake__test_structure_load_with_env() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let options = StructureLoad {
        extra_flags: strings(&["--noop"]),
        ..StructureLoad::default()
    };
    let u = "postgres://jane:s3cr3t@my.server.tld:2345/my-app-db";
    let called = loads_with("l3", u, "awesome-file.sql", options).await;
    let env = [
        "PGHOST=my.server.tld",
        "PGPASSWORD=s3cr3t",
        "PGPORT=2345",
        "PGUSER=jane",
    ];
    let expected = (
        strings(&env),
        psql_args("awesome-file.sql", &["--noop"], "my-app-db"),
    );
    check("L569", &(called == expected));
}

#[tokio::test]
async fn adapters__postgresql__postgresql_rake__test_structure_load_with_ssl_env() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let options = StructureLoad {
        extra_flags: strings(&["--noop"]),
        ..StructureLoad::default()
    };
    let u = "postgres:///my-app-db?sslmode=verify-full&sslcert=client.crt&sslkey=client.key&sslrootcert=root.crt";
    let called = loads_with("l4", u, "awesome-file.sql", options).await;
    let env = [
        "PGSSLCERT=client.crt",
        "PGSSLKEY=client.key",
        "PGSSLMODE=verify-full",
        "PGSSLROOTCERT=root.crt",
    ];
    let expected = (
        strings(&env),
        psql_args("awesome-file.sql", &["--noop"], "my-app-db"),
    );
    check("L584", &(called == expected));
}

#[tokio::test]
async fn adapters__postgresql__postgresql_rake__test_structure_load_with_hash_extra_flags_for_a_different_driver(
) {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let options = StructureLoad::default().flags_by_driver(APP, [("mysql2", strings(&["--noop"]))]);
    let called = loads_with("l5", APP, "awesome-file.sql", options).await;
    let expected = (Vec::new(), psql_args("awesome-file.sql", &[], "my-app-db"));
    check("L598", &(called == expected));
}

#[tokio::test]
async fn adapters__postgresql__postgresql_rake__test_structure_load_with_hash_extra_flags_for_the_correct_driver(
) {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let options =
        StructureLoad::default().flags_by_driver(APP, [("postgresql", strings(&["--noop"]))]);
    let called = loads_with("l6", APP, "awesome-file.sql", options).await;
    let expected = (
        Vec::new(),
        psql_args("awesome-file.sql", &["--noop"], "my-app-db"),
    );
    check("L609", &(called == expected));
}

#[tokio::test]
async fn adapters__postgresql__postgresql_rake__test_structure_load_accepts_path_with_spaces() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let called = loads_with("l7", APP, "awesome file.sql", StructureLoad::default()).await;
    let expected = (Vec::new(), psql_args("awesome file.sql", &[], "my-app-db"));
    let ran = loaded("l7", "awesome file.sql", &StructureLoad::default()).await;
    check("L618", &(ran && called == expected));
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
