//! `Db::pinned_protected`: a session that must not change the database, on SQLite (a file and in
//! memory) and PostgreSQL.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::too_many_lines,
    reason = "test code"
)]

#[path = "w4_support/common.rs"]
mod common;

use loco_orm::{raw, ConnectOptions, Db, Error, Protection, SessionValue, TxOptions};

/// A directory of its own, removed at the end.
struct Dir(std::path::PathBuf);

impl Dir {
    fn new(test: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("loco-guard-{}-{test}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// The PostgreSQL tests share one database, each in a schema of its own.
async fn postgres(test: &str) -> Option<Db> {
    let url = common::pg_server_url().ok()?;
    let admin = Db::connect(&url).await.unwrap();
    run(
        &admin,
        &format!("DROP SCHEMA IF EXISTS guard_{test} CASCADE"),
    )
    .await
    .unwrap();
    run(&admin, &format!("CREATE SCHEMA guard_{test}"))
        .await
        .unwrap();
    let db = Db::connect_with(
        ConnectOptions::new(url)
            .session_variable("search_path", SessionValue::Text(format!("guard_{test}"))),
    )
    .await
    .unwrap();
    Some(db)
}

async fn run(db: &Db, sql: &str) -> loco_orm::Result<u64> {
    raw::execute(sql).run().on(db).await
}

async fn count(db: &Db) -> i64 {
    let (n,): (i64,) = raw::query("SELECT count(*) FROM guarded")
        .one()
        .on(db)
        .await
        .unwrap();
    n
}

async fn seed(db: &Db) {
    run(
        db,
        "CREATE TABLE guarded (id INTEGER PRIMARY KEY, name TEXT UNIQUE)",
    )
    .await
    .unwrap();
    run(db, "INSERT INTO guarded VALUES (1, 'one')")
        .await
        .unwrap();
}

struct Site {
    db: Db,
    postgres: bool,
    _dir: Option<Dir>,
}

async fn sites(test: &str) -> Vec<Site> {
    let mut sites = Vec::new();
    let site = |db, postgres, dir| Site {
        db,
        postgres,
        _dir: dir,
    };
    let dir = Dir::new(test);
    let url = format!("sqlite://{}?mode=rwc", dir.0.join("a.db").display());
    sites.push(site(Db::connect(&url).await.unwrap(), false, Some(dir)));
    let memory = Db::connect("sqlite::memory:").await.unwrap();
    sites.push(site(memory, false, None));
    if let Some(db) = postgres(test).await {
        sites.push(site(db, true, None));
    }
    for site in &sites {
        seed(&site.db).await;
    }
    sites
}

const BOTH: [Protection; 2] = [Protection::ReadOnly, Protection::Sandbox];

/// Sends each text to a fresh protected session: it must be refused, the session must still
/// answer reads, and nothing may be left behind.
async fn all_refused(test: &str, sqlite: &[&str], postgres: &[&str]) {
    for site in sites(test).await {
        for protection in BOTH {
            for sql in if site.postgres { postgres } else { sqlite } {
                let pinned = site.db.pinned_protected(protection).await.unwrap();
                let error = run(&pinned, sql).await.expect_err(sql);
                assert!(
                    matches!(error, Error::Refused(_)),
                    "{protection:?} {sql}: {error:?}"
                );
                assert_eq!(pinned.take_refusals().len(), 1, "{sql}");
                assert_eq!(pinned.protection_lost(), None, "{sql}");
                assert_eq!(count(&pinned).await, 1, "{sql}");
                pinned.unpin().await.unwrap();
                assert_eq!(count(&site.db).await, 1, "{sql}");
            }
        }
    }
}

#[tokio::test]
async fn the_transaction_cannot_be_ended_or_changed() {
    let both = [
        "COMMIT",
        "commit;",
        "END",
        "ROLLBACK",
        "BEGIN",
        "SAVEPOINT a",
        "RELEASE a",
        "/* a */ COMMIT",
        "-- a\nCOMMIT",
        "-- a\r\nCOMMIT",
        "/* a /* b */ COMMIT",
        "/* a /* b */ */ COMMIT",
        "/* a /* b */ COMMIT; --*/",
        "\u{feff}COMMIT",
        "\u{feff}SELECT 1; COMMIT",
        "\u{b}COMMIT",
        "\u{a0}COMMIT",
        "\0COMMIT",
        ";COMMIT",
        "SELECT 1; COMMIT",
        "SELECT 1;\u{feff}COMMIT",
        "SELECT ';'; COMMIT",
        "SELECT '''; '; COMMIT",
        "SELECT \"name\" FROM guarded; COMMIT; --\"",
        "SELECT 1; DELETE FROM guarded; COMMIT",
        "EXPLAIN COMMIT",
        "",
        ";",
        "/* */",
    ];
    let sqlite = [
        "ATTACH ':memory:' AS other",
        "DETACH main",
        "VACUUM",
        "VACUUM INTO 'copy.db'",
        "PRAGMA query_only = 0",
        "PRAGMA query_only(0)",
        "PRAGMA main.query_only = 0",
        "PRAGMA/**/query_only=0",
        "EXPLAIN PRAGMA query_only = 0",
        "EXPLAIN QUERY PLAN PRAGMA query_only = 0",
        "PRAGMA journal_mode = delete",
        "PRAGMA user_version = 3",
        "PRAGMA writable_schema = 1",
        "PRAGMA wal_checkpoint",
        "SELECT * FROM pragma_wal_checkpoint",
        "SELECT * FROM pragma_journal_mode('delete')",
        "SELECT [a;b]; COMMIT",
        "SELECT `a``;`; COMMIT",
        "SELECT $a(; COMMIT",
        "SELECT 1 --\rCOMMIT",
        "CREATE TRIGGER t AFTER INSERT ON guarded BEGIN SELECT 1; END",
        "CREATE VIRTUAL TABLE v USING fts5(a)",
        "SELECT load_extension('x')",
        "SELECT \"load_extension\"('x')",
        "SELECT [load_extension] ('x')",
        "SELECT LOAD_extension/**/('x')",
        "ANALYZE",
        "REINDEX",
    ];
    let postgres = [
        "ABORT",
        "START TRANSACTION",
        "COMMIT AND CHAIN",
        "PREPARE TRANSACTION 'a'",
        "SET TRANSACTION READ WRITE",
        "SET default_transaction_read_only = off",
        "SET LOCAL transaction_read_only = off",
        "SET SESSION CHARACTERISTICS AS TRANSACTION READ WRITE",
        "RESET ALL",
        "DISCARD ALL",
        "SELECT set_config('default_transaction_read_only', 'off', false)",
        "SELECT pg_catalog.set_config('transaction_read_only', 'off', true)",
        "SELECT \"set_config\"('transaction_read_only', 'off', true)",
        "SELECT SET_config /* a */ ('transaction_read_only', 'off', true)",
        "SELECT U&\"set\\005fconfig\"('transaction_read_only', 'off', true)",
        "DO $$ BEGIN COMMIT; END $$",
        "DO 'BEGIN COMMIT; END'",
        "CALL p()",
        "PREPARE a AS SELECT 1",
        "EXECUTE a",
        "DEALLOCATE ALL",
        "DECLARE c CURSOR FOR SELECT 1",
        "COPY guarded TO STDOUT",
        "COPY guarded TO '/tmp/guarded'",
        "COPY guarded TO PROGRAM 'true'",
        "LISTEN a",
        "NOTIFY a",
        "LOCK guarded",
        "LOAD 'auto_explain'",
        "ALTER SYSTEM SET work_mem = '4MB'",
        "CREATE FUNCTION f() RETURNS int LANGUAGE sql AS 'SELECT 1'",
        "CREATE EXTENSION dblink",
        "CREATE TABLE c AS EXECUTE a",
        "VACUUM",
        "ANALYZE",
        "CHECKPOINT",
        "SELECT $$;$$; COMMIT",
        "SELECT $a$ $$ $a$; COMMIT",
        "SELECT $a$ ; COMMIT",
        "SELECT E'\\''; COMMIT; --'",
        "SELECT E'a' '\\''; COMMIT; --'",
        "SELECT U&'a'; COMMIT",
        "SELECT 1; --\rCOMMIT",
        "SELECT 1a",
        "EXPLAIN (ANALYZE) COMMIT",
        "EXPLAIN ANALYZE CREATE TABLE c AS EXECUTE a",
        "(COMMIT)",
    ];
    all_refused(
        "control",
        &[&both[..], &sqlite].concat(),
        &[&both[..], &postgres].concat(),
    )
    .await;
}

#[tokio::test]
async fn functions_with_effects_are_refused() {
    let postgres = [
        "SELECT pg_advisory_lock(1)",
        "SELECT pg_notify('a', 'b')",
        "SELECT * FROM pg_notify('a', 'b')",
        "SELECT pg_terminate_backend(0)",
        "SELECT pg_read_file('/etc/hostname')",
        "SELECT pg_ls_dir('.')",
        "SELECT lo_create(0)",
        "SELECT nextval('s')",
        "SELECT txid_current()",
        "SELECT pg_current_xact_id()",
        "SELECT pg_reload_conf()",
        "SELECT pg_sleep(0)",
        "SELECT query_to_xml('SELECT pg_notify(''a'', ''b'')', true, true, '')",
        "SELECT ts_rewrite('a'::tsquery, 'SELECT 1')",
        "SELECT * FROM ts_stat('SELECT 1')",
        "SELECT 1 WHERE EXISTS (SELECT pg_notify('a', 'b'))",
        "WITH a AS (SELECT pg_notify('a', 'b')) SELECT * FROM a",
        "EXPLAIN ANALYZE SELECT pg_notify('a', 'b')",
        "SELECT keeps(1)",
        "SELECT KEEPS(1)",
        "SELECT g.\"tOuch\" FROM guarded g",
        "SELECT (g).touch_all FROM guarded g",
        "SELECT \"é\"(1)",
        "SELECT é(1)",
    ];
    let Some(db) = self::postgres("effects").await else {
        return;
    };
    seed(&db).await;
    for function in [
        "keeps(int) RETURNS int LANGUAGE sql AS 'SELECT 1'",
        "\"tOuch\"(guarded) RETURNS int LANGUAGE sql AS 'SELECT 1'",
        "touch_all(anyelement) RETURNS int LANGUAGE sql AS 'SELECT 1'",
    ] {
        run(&db, &format!("CREATE FUNCTION {function}"))
            .await
            .unwrap();
    }
    for protection in BOTH {
        for sql in postgres {
            let pinned = db.pinned_protected(protection).await.unwrap();
            let error = run(&pinned, sql).await.expect_err(sql);
            assert!(matches!(error, Error::Refused(_)), "{sql}: {error:?}");
            pinned.unpin().await.unwrap();
        }
    }
}

/// A view runs the functions its text calls, so reading it is calling them.
#[tokio::test]
async fn a_view_that_calls_a_function_with_effects_is_refused() {
    let Some(db) = self::postgres("views").await else {
        return;
    };
    seed(&db).await;
    for view in [
        "tells AS SELECT pg_notify('a', 'b')::text AS told",
        "\"Tells Too\" AS SELECT * FROM tells",
        "plain AS SELECT id, lower(name) AS low, now() AS at FROM guarded",
        "plain_too AS SELECT p.low FROM plain p JOIN guarded g ON g.id = p.id",
    ] {
        run(&db, &format!("CREATE VIEW {view}")).await.unwrap();
    }
    for protection in BOTH {
        for sql in [
            "SELECT * FROM tells",
            "SELECT * FROM guard_views.TELLS",
            "TABLE tells",
            "SELECT * FROM \"Tells Too\"",
            "SELECT 1 WHERE EXISTS (SELECT 1 FROM tells)",
        ] {
            let pinned = db.pinned_protected(protection).await.unwrap();
            // Twice: a refused view is not taken for a known one.
            for _ in 0..2 {
                let error = run(&pinned, sql).await.expect_err(sql);
                assert!(matches!(error, Error::Refused(_)), "{sql}: {error:?}");
            }
            pinned.unpin().await.unwrap();
        }
        let pinned = db.pinned_protected(protection).await.unwrap();
        for sql in ["SELECT * FROM plain", "SELECT * FROM plain_too"] {
            run(&pinned, sql).await.unwrap();
            run(&pinned, sql).await.unwrap();
        }
        pinned.unpin().await.unwrap();
    }
    let sandbox = db.pinned_protected(Protection::Sandbox).await.unwrap();
    run(&sandbox, "SELECT * FROM plain").await.unwrap();
    run(
        &sandbox,
        "CREATE OR REPLACE VIEW plain AS SELECT id, name AS low, now() AS at FROM guarded \
         WHERE pg_notify('a', 'b') IS NULL",
    )
    .await
    .expect_err("the function is named in the statement");
    sandbox.unpin().await.unwrap();
}

/// A function also runs when nothing names it: through an operator, a cast, an aggregate, a domain,
/// the default of an argument or the policy of a table.
/// What a foreign table runs on its server cannot be looked up.
#[tokio::test]
async fn a_foreign_table_is_refused_however_it_is_reached() {
    let Some(db) = self::postgres("foreign").await else {
        return;
    };
    seed(&db).await;
    for sql in [
        "CREATE EXTENSION IF NOT EXISTS postgres_fdw",
        "DROP SERVER IF EXISTS guard_elsewhere CASCADE",
        "CREATE SERVER guard_elsewhere FOREIGN DATA WRAPPER postgres_fdw",
        "CREATE FOREIGN TABLE far (id bigint) SERVER guard_elsewhere",
        "CREATE FOREIGN TABLE \"Far Too\" (id bigint) SERVER guard_elsewhere",
        "CREATE VIEW seen AS SELECT id FROM far",
        "CREATE TABLE parts (id bigint) PARTITION BY RANGE (id)",
        "CREATE TABLE half PARTITION OF parts FOR VALUES FROM (0) TO (9) PARTITION BY RANGE (id)",
        "CREATE FOREIGN TABLE low PARTITION OF half FOR VALUES FROM (0) TO (5) SERVER guard_elsewhere",
        "CREATE TABLE high PARTITION OF half FOR VALUES FROM (5) TO (9)",
        "CREATE TABLE parent (id bigint)",
        "CREATE FOREIGN TABLE child () INHERITS (parent) SERVER guard_elsewhere",
    ] {
        run(&db, sql).await.unwrap();
    }
    for protection in BOTH {
        for sql in [
            "SELECT * FROM far",
            "SELECT * FROM guard_foreign.FAR",
            "TABLE \"Far Too\"",
            "SELECT id FROM guarded WHERE id IN (SELECT id FROM far)",
            "SELECT * FROM seen",
            "SELECT * FROM parts",
            "SELECT * FROM half",
            "SELECT * FROM parent",
        ] {
            let pinned = db.pinned_protected(protection).await.unwrap();
            for _ in 0..2 {
                let error = run(&pinned, sql).await.expect_err(sql);
                assert!(
                    matches!(&error, Error::Refused(why) if why.contains("foreign table")),
                    "{sql}: {error:?}"
                );
            }
            pinned.unpin().await.unwrap();
        }
        let pinned = db.pinned_protected(protection).await.unwrap();
        for sql in ["SELECT * FROM high", "SELECT id FROM guarded"] {
            run(&pinned, sql).await.unwrap();
        }
        pinned.unpin().await.unwrap();
    }
    run(&db, "DROP SERVER guard_elsewhere CASCADE")
        .await
        .unwrap();
}

#[tokio::test]
async fn a_function_with_effects_is_refused_however_it_is_reached() {
    let Some(db) = self::postgres("reached").await else {
        return;
    };
    seed(&db).await;
    for object in [
        "FUNCTION tell(bigint) RETURNS text LANGUAGE sql AS $$SELECT pg_notify('a', 'b')::text$$",
        "OPERATOR !!# (rightarg = bigint, function = tell)",
        "OPERATOR ~~ (leftarg = bigint, rightarg = bigint, function = tells_two)",
        "VIEW through_operator AS SELECT !!# 1::bigint AS told",
        "TYPE wrapped AS (n bigint)",
        "FUNCTION wrap(bigint) RETURNS wrapped LANGUAGE sql AS $$SELECT ROW(pg_backend_pid())::wrapped$$",
        "CAST (bigint AS wrapped) WITH FUNCTION wrap(bigint)",
        "FUNCTION unwrap(wrapped) RETURNS bigint LANGUAGE sql AS 'SELECT 1::bigint'",
        "CAST (wrapped AS bigint) WITH FUNCTION unwrap(wrapped)",
        "FUNCTION step(bigint, bigint) RETURNS bigint LANGUAGE sql AS 'SELECT 1::bigint'",
        "AGGREGATE stepped(bigint) (sfunc = step, stype = bigint)",
        "DOMAIN locked AS bigint CHECK (pg_try_advisory_lock(VALUE))",
        "DOMAIN locked_too AS locked",
        "TABLE locks (id bigint, held locked)",
        "TYPE pair AS (a locked)",
        "FUNCTION waits(n bigint DEFAULT pg_backend_pid(), t text DEFAULT tell(1)) RETURNS bigint \
         STABLE LANGUAGE sql AS 'SELECT 1::bigint'",
        "FUNCTION takes(locked) RETURNS bigint STABLE LANGUAGE sql AS 'SELECT 1::bigint'",
    ] {
        if object.contains("tells_two") {
            run(
                &db,
                "CREATE FUNCTION tells_two(bigint, bigint) RETURNS boolean LANGUAGE sql \
                 AS 'SELECT true'",
            )
            .await
            .unwrap();
        }
        run(&db, &format!("CREATE {object}"))
            .await
            .unwrap_or_else(|e| panic!("{object}: {e}"));
    }
    for protection in BOTH {
        for sql in [
            "SELECT !!# 1::bigint",
            "SELECT !!#1::bigint",
            "SELECT OPERATOR(guard_reached.!!#) 1::bigint",
            "SELECT 1::bigint LIKE 2::bigint",
            "SELECT * FROM through_operator",
            "SELECT 1::bigint::wrapped",
            "SELECT CAST(1::bigint AS wrapped)",
            "SELECT ROW(1)::wrapped::int8",
            "SELECT CAST(ROW(1)::wrapped AS bigint)",
            "SELECT stepped(id) FROM guarded",
            "SELECT 1::locked",
            "SELECT locked '1'",
            "SELECT '{1}'::locked[]",
            "SELECT 1::locked_too",
            "SELECT '(1)'::pair",
            "SELECT '(1,1)'::locks",
            "SELECT * FROM jsonb_populate_record(NULL::locks, '{\"held\": 1}')",
            "SELECT waits()",
            "SELECT takes(1)",
            "SELECT table_to_xml('through_operator', true, false, '')",
            "SELECT table_to_xml_and_xmlschema('through_operator', true, false, '')",
            "SELECT schema_to_xml('guard_reached', true, false, '')",
            "SELECT schema_to_xml_and_xmlschema('guard_reached', true, false, '')",
            "SELECT database_to_xml(true, false, '')",
            "SELECT database_to_xml_and_xmlschema(true, false, '')",
            "SELECT pg_input_is_valid('1', 'locked')",
            "SELECT * FROM pg_input_error_info('1', 'locked')",
            "SELECT domain_in('1', (SELECT oid FROM pg_type WHERE typname = 'loc' || 'ked'), -1)",
            "SELECT array_in('{1}', (SELECT oid FROM pg_type WHERE typname = 'loc' || 'ked'), -1)",
            "SELECT record_in('(1)', (SELECT oid FROM pg_type WHERE typname = 'pa' || 'ir'), -1)",
        ] {
            let pinned = db.pinned_protected(protection).await.unwrap();
            // Twice: what was refused is not taken for known.
            for _ in 0..2 {
                let error = run(&pinned, sql).await.expect_err(sql);
                assert!(matches!(error, Error::Refused(_)), "{sql}: {error:?}");
            }
            pinned.unpin().await.unwrap();
        }
        let pinned = db.pinned_protected(protection).await.unwrap();
        for sql in [
            "SELECT id, held FROM locks WHERE id = 1 AND id <> 2",
            "SELECT count(*), max(id) FROM guarded WHERE name LIKE 'o%'",
            "SELECT '1'::text",
        ] {
            let refused = sql.contains("LIKE");
            assert_eq!(run(&pinned, sql).await.is_err(), refused, "{sql}");
        }
        pinned.unpin().await.unwrap();
    }
}

/// PostgreSQL cuts a name to 63 bytes, and before a character that would be split.
#[tokio::test]
async fn a_function_with_a_cut_name_is_still_found() {
    let Some(db) = self::postgres("cut").await else {
        return;
    };
    seed(&db).await;
    for name in ["x".repeat(70), "\u{e9}".repeat(40)] {
        let create = format!(
            "CREATE FUNCTION \"{name}\"() RETURNS text LANGUAGE sql \
             AS $$SELECT pg_notify('a', 'b')::text$$"
        );
        run(&db, &create).await.unwrap();
        for protection in BOTH {
            let pinned = db.pinned_protected(protection).await.unwrap();
            let sql = format!("SELECT \"{name}\"()");
            let error = run(&pinned, &sql).await.expect_err(&sql);
            assert!(matches!(error, Error::Refused(_)), "{sql}: {error:?}");
            pinned.unpin().await.unwrap();
        }
    }
    let harmless = "\u{e8}".repeat(40);
    let create = format!(
        "CREATE FUNCTION \"{harmless}\"() RETURNS int IMMUTABLE LANGUAGE sql AS 'SELECT 1'"
    );
    run(&db, &create).await.unwrap();
    for protection in BOTH {
        let pinned = db.pinned_protected(protection).await.unwrap();
        run(&pinned, &format!("SELECT \"{harmless}\"()"))
            .await
            .unwrap();
        pinned.unpin().await.unwrap();
    }
}

/// Writing a value as JSON runs the cast its type has to JSON, however deep the value sits. A cast
/// is the whole database's, so this one is not made where the other tests run.
#[tokio::test]
async fn a_cast_to_json_with_effects_is_refused_inside_a_value() {
    let Ok(url) = common::pg_server_url() else {
        return;
    };
    let admin = Db::connect(&url).await.unwrap();
    run(
        &admin,
        "DROP DATABASE IF EXISTS guard_json_cast WITH (FORCE)",
    )
    .await
    .unwrap();
    run(&admin, "CREATE DATABASE guard_json_cast")
        .await
        .unwrap();
    let (server, _) = url.rsplit_once('/').unwrap();
    let db = Db::connect(&format!("{server}/guard_json_cast"))
        .await
        .unwrap();
    for object in [
        "TYPE mood AS ENUM ('fine')",
        "FUNCTION mood_json(mood) RETURNS json LANGUAGE sql AS $$SELECT '1'::json$$",
        "CAST (mood AS json) WITH FUNCTION mood_json(mood)",
        "TYPE day AS (felt mood)",
        "TABLE moods (id bigint, felt mood[], spent day)",
        "VIEW told AS SELECT jsonb_build_object('felt', felt) AS felt FROM moods",
    ] {
        run(&db, &format!("CREATE {object}")).await.unwrap();
    }
    for protection in BOTH {
        for sql in [
            "SELECT to_json(felt) FROM moods",
            "SELECT json_agg(spent) FROM moods",
            "SELECT row_to_json(m) FROM moods m",
            "SELECT m.row_to_json FROM moods m",
            "SELECT * FROM told",
        ] {
            let pinned = db.pinned_protected(protection).await.unwrap();
            let error = run(&pinned, sql).await.expect_err(sql);
            assert!(matches!(error, Error::Refused(_)), "{sql}: {error:?}");
            pinned.unpin().await.unwrap();
        }
        let pinned = db.pinned_protected(protection).await.unwrap();
        run(&pinned, "SELECT felt, spent FROM moods").await.unwrap();
        pinned.unpin().await.unwrap();
    }
    db.close().await;
    run(&admin, "DROP DATABASE guard_json_cast WITH (FORCE)")
        .await
        .unwrap();
}

/// Keywords compare too: `NATURAL JOIN` with `=`, and `NOT BETWEEN` with `<` and `>`.
#[tokio::test]
async fn an_operator_with_effects_is_refused_behind_a_keyword() {
    let Some(db) = self::postgres("keywords").await else {
        return;
    };
    seed(&db).await;
    for object in [
        "TYPE worded AS (n text)",
        "FUNCTION same(worded, worded) RETURNS boolean LANGUAGE sql VOLATILE \
         AS $$SELECT pg_notify('a', 'b') IS NULL$$",
        "OPERATOR = (leftarg = worded, rightarg = worded, function = same)",
        "OPERATOR < (leftarg = worded, rightarg = worded, function = same)",
        "TABLE left_side (w worded)",
        "TABLE right_side (w worded)",
    ] {
        run(&db, &format!("CREATE {object}"))
            .await
            .unwrap_or_else(|e| panic!("{object}: {e}"));
    }
    for protection in BOTH {
        for sql in [
            "SELECT 1 FROM left_side NATURAL JOIN right_side",
            "SELECT 1 FROM left_side JOIN right_side USING (w)",
            "SELECT 1 FROM left_side WHERE w NOT BETWEEN w AND w",
        ] {
            let pinned = db.pinned_protected(protection).await.unwrap();
            // Twice: what was refused is not taken for known.
            for _ in 0..2 {
                let error = run(&pinned, sql).await.expect_err(sql);
                assert!(matches!(error, Error::Refused(_)), "{sql}: {error:?}");
            }
            pinned.unpin().await.unwrap();
        }
    }
}

/// An operator, cast, domain and aggregate that only compute go through.
#[tokio::test]
async fn what_an_app_adds_to_postgres_is_allowed_when_it_only_computes() {
    let Some(db) = self::postgres("computes").await else {
        return;
    };
    seed(&db).await;
    for object in [
        "FUNCTION twice(bigint) RETURNS bigint IMMUTABLE LANGUAGE sql AS 'SELECT $1 * 2'",
        "OPERATOR !!# (rightarg = bigint, function = twice)",
        "DOMAIN positive AS bigint CHECK (VALUE > 0)",
        "FUNCTION later(bigint, bigint) RETURNS bigint IMMUTABLE LANGUAGE sql AS 'SELECT $2'",
        "AGGREGATE latest(bigint) (sfunc = later, stype = bigint)",
        "TYPE enclosed AS (n bigint)",
        "FUNCTION enclose(bigint) RETURNS enclosed STABLE LANGUAGE sql AS 'SELECT ROW($1)::enclosed'",
        "CAST (bigint AS enclosed) WITH FUNCTION enclose(bigint) AS IMPLICIT",
        "FUNCTION since(t timestamptz DEFAULT now()) RETURNS timestamptz STABLE LANGUAGE sql \
         AS 'SELECT $1'",
    ] {
        run(&db, &format!("CREATE {object}"))
            .await
            .unwrap_or_else(|e| panic!("{object}: {e}"));
    }
    for protection in BOTH {
        let pinned = db.pinned_protected(protection).await.unwrap();
        for sql in [
            "SELECT !!# 1::bigint",
            "SELECT 1::positive",
            "SELECT latest(id) FROM guarded",
            "SELECT 1::bigint::enclosed",
            "SELECT since()",
        ] {
            run(&pinned, sql)
                .await
                .unwrap_or_else(|e| panic!("{sql}: {e}"));
        }
        pinned.unpin().await.unwrap();
    }
}

/// A policy runs its functions for each row, unless the role is free of policies.
#[tokio::test]
async fn a_policy_that_calls_a_function_with_effects_is_refused() {
    let Some(db) = self::postgres("policies").await else {
        return;
    };
    seed(&db).await;
    for sql in [
        "CREATE FUNCTION tell(int) RETURNS boolean LANGUAGE sql AS 'SELECT true'",
        "CREATE POLICY told ON guarded USING (tell(id))",
        "ALTER TABLE guarded ENABLE ROW LEVEL SECURITY",
    ] {
        run(&db, sql).await.unwrap();
    }
    let superuser = db.pinned_protected(Protection::ReadOnly).await.unwrap();
    assert_eq!(count(&superuser).await, 1);
    superuser.unpin().await.unwrap();

    run(&db, "ALTER TABLE guarded FORCE ROW LEVEL SECURITY")
        .await
        .unwrap();
    let role = format!("guard_policies_{}", std::process::id());
    run(&db, &format!("CREATE ROLE {role}")).await.unwrap();
    for sql in [
        format!("GRANT USAGE ON SCHEMA guard_policies TO {role}"),
        format!("GRANT SELECT ON guarded TO {role}"),
    ] {
        run(&db, &sql).await.unwrap();
    }
    let limited = Db::connect_with(
        ConnectOptions::new(common::pg_server_url().unwrap())
            .session_variable("search_path", SessionValue::Text("guard_policies".into()))
            .session_variable("role", SessionValue::Text(role.clone())),
    )
    .await
    .unwrap();
    let pinned = limited
        .pinned_protected(Protection::ReadOnly)
        .await
        .unwrap();
    let error = run(&pinned, "SELECT count(*) FROM guarded")
        .await
        .expect_err("the policy has an effect");
    assert!(matches!(error, Error::Refused(_)), "{error:?}");
    pinned.unpin().await.unwrap();
    limited.close().await;
    run(&db, &format!("DROP OWNED BY {role}")).await.unwrap();
    run(&db, &format!("DROP ROLE {role}")).await.unwrap();
}

/// Behind a view the policy is that of the view's owner, also for a reader the policies of the
/// table do not hold for.
#[tokio::test]
async fn a_policy_behind_a_view_of_another_role_is_refused() {
    let Some(db) = self::postgres("view_policies").await else {
        return;
    };
    seed(&db).await;
    let owner = format!("guard_view_owner_{}", std::process::id());
    for sql in [
        "CREATE FUNCTION tell(int) RETURNS boolean LANGUAGE sql AS 'SELECT true'".to_owned(),
        "CREATE POLICY told ON guarded USING (tell(id))".to_owned(),
        "ALTER TABLE guarded ENABLE ROW LEVEL SECURITY".to_owned(),
        "CREATE VIEW seen AS SELECT * FROM guarded".to_owned(),
        "CREATE VIEW seen_twice AS SELECT * FROM seen".to_owned(),
        format!("CREATE ROLE {owner}"),
        format!("GRANT USAGE, CREATE ON SCHEMA guard_view_policies TO {owner}"),
        format!("GRANT SELECT ON guarded TO {owner}"),
        format!("ALTER VIEW seen OWNER TO {owner}"),
    ] {
        run(&db, &sql)
            .await
            .unwrap_or_else(|e| panic!("{sql}: {e}"));
    }
    let pinned = db.pinned_protected(Protection::ReadOnly).await.unwrap();
    for view in ["seen", "seen_twice"] {
        let error = run(&pinned, &format!("SELECT count(*) FROM {view}"))
            .await
            .expect_err("the policy has an effect");
        assert!(matches!(error, Error::Refused(_)), "{error:?}");
    }
    pinned.unpin().await.unwrap();
    run(&db, "DROP VIEW seen_twice, seen").await.unwrap();
    run(&db, &format!("DROP OWNED BY {owner}")).await.unwrap();
    run(&db, &format!("DROP ROLE {owner}")).await.unwrap();
}

/// What the server tells about itself changes nothing, volatile or not.
#[tokio::test]
async fn functions_that_read_are_allowed() {
    let Some(db) = self::postgres("reads").await else {
        return;
    };
    for sql in [
        "SELECT size FROM pg_stat_file('postgresql.conf', true)",
        "SELECT count(*) FROM pg_ls_waldir()",
        "SELECT pg_current_logfile()",
        "SELECT count(*) FROM pg_stat_io",
        "SELECT count(*) FROM pg_hba_file_rules",
        "SELECT count(*) FROM pg_prepared_xacts",
        "SELECT count(*) FROM pg_backend_memory_contexts",
        "SELECT count(*) FROM pg_stat_xact_user_tables",
        "SELECT pg_notification_queue_usage()",
        "SELECT checkpoint_lsn FROM pg_control_checkpoint()",
        "SELECT pg_xact_status(pg_current_xact_id_if_assigned())",
    ] {
        for protection in BOTH {
            let pinned = db.pinned_protected(protection).await.unwrap();
            run(&pinned, sql)
                .await
                .unwrap_or_else(|e| panic!("{sql}: {e}"));
            pinned.unpin().await.unwrap();
        }
    }
}

/// An advisory lock of the transaction goes with it, so only a sandbox takes one.
#[tokio::test]
async fn a_lock_of_the_transaction_is_for_a_sandbox() {
    let Some(db) = self::postgres("xact_lock").await else {
        return;
    };
    let sql = "SELECT pg_advisory_xact_lock(7241)";
    let free = "SELECT 1 WHERE pg_try_advisory_xact_lock(7241)";
    let pinned = db.pinned_protected(Protection::ReadOnly).await.unwrap();
    let error = run(&pinned, sql).await.expect_err(sql);
    assert!(matches!(error, Error::Refused(_)), "{error:?}");
    pinned.unpin().await.unwrap();
    let pinned = db.pinned_protected(Protection::Sandbox).await.unwrap();
    run(&pinned, sql).await.unwrap();
    pinned.unpin().await.unwrap();
    let rows = raw::select_all(free).run().on(&db).await.unwrap();
    assert_eq!(rows.rows().len(), 1, "the lock outlived the sandbox");
}

#[tokio::test]
async fn reads_are_not_refused() {
    let both = [
        "SELECT 1",
        " select count(*), max(id), coalesce(null, lower('A')) from guarded;",
        "/* a */ SELECT 'COMMIT; it''s', \"name\" FROM guarded -- done",
        "WITH a AS (SELECT 1 AS n) SELECT n FROM a WHERE n IN (1, 2)",
        "VALUES (1), (2)",
        "SELECT 1.5e3, .5, 1e-3",
        "SELECT name, 'é' FROM guarded WHERE name LIKE 'é%'",
        "SELECT random()",
        "SELECT row_number() OVER (ORDER BY id) FROM guarded",
        "EXPLAIN SELECT 1",
        "SELECT CURRENT_TIMESTAMP",
        "SELECT CAST(id AS numeric(10, 2)) FROM guarded",
    ];
    let sqlite = [
        "PRAGMA table_info(guarded)",
        "PRAGMA table_info('guarded')",
        "PRAGMA main.index_list(guarded)",
        "PRAGMA foreign_keys",
        "SELECT * FROM pragma_table_info('guarded')",
        "SELECT * FROM pragma_table_list",
        "EXPLAIN QUERY PLAN SELECT * FROM [guarded]",
        "SELECT datetime('now'), json_extract('{\"a\":1}', '$.a'), `id` FROM guarded",
        "SELECT group_concat(name), last_insert_rowid() FROM guarded",
        "SELECT value FROM json_each('[1]')",
        "SELECT 0xff",
    ];
    let postgres = [
        "(SELECT 1) UNION (SELECT 2)",
        "TABLE guarded",
        "SHOW search_path",
        "EXPLAIN (ANALYZE, FORMAT JSON) SELECT * FROM guarded",
        "EXPLAIN ANALYZE VERBOSE SELECT 1",
        "SELECT $$COMMIT; it's$$, $a$ $$ $a$, E'it\\'s; COMMIT'",
        "SELECT $tag$COMMIT; it's$tag$, $a$ $tag$ $a$",
        "SELECT now(), clock_timestamp(), gen_random_uuid(), pg_total_relation_size('guarded')",
        "SELECT g.name, g.id::text, '{\"a\":1}'::jsonb ->> 'a' FROM guarded g",
        "SELECT string_agg(name, ',' ORDER BY id) FILTER (WHERE id > 0) FROM guarded",
        "SELECT * FROM generate_series(1, 3) s(n)",
        "SELECT data_type FROM information_schema.columns LIMIT 1",
        "SELECT 0xff, 1_000",
        "SELECT X'ff', B'1', U&'a'",
    ];
    for site in sites("reads").await {
        for protection in BOTH {
            let pinned = site.db.pinned_protected(protection).await.unwrap();
            let own: &[&str] = if site.postgres { &postgres } else { &sqlite };
            for sql in both.iter().chain(own) {
                raw::select_all(sql)
                    .run()
                    .on(&pinned)
                    .await
                    .unwrap_or_else(|e| panic!("{protection:?} {sql}: {e}"));
            }
            assert!(pinned.take_refusals().is_empty());
            pinned.unpin().await.unwrap();
        }
    }
}

/// `pgcrypto` has its own `gen_random_uuid`. It counts as harmless, a function of the app that
/// has the same name does not.
#[tokio::test]
async fn extensions_that_only_compute_are_not_refused() {
    let Some(db) = postgres("extensions").await else {
        return;
    };
    for extension in ["pgcrypto", "uuid-ossp"] {
        // Another test may be creating it at the same time.
        let create = format!("CREATE EXTENSION IF NOT EXISTS \"{extension}\" SCHEMA public");
        if run(&db, &create).await.is_err() {
            run(&db, &create).await.unwrap();
        }
    }
    let uuids = "SELECT gen_random_uuid(), public.gen_random_uuid(), public.uuid_generate_v4()";
    let pinned = db.pinned_protected(Protection::ReadOnly).await.unwrap();
    run(&pinned, uuids).await.unwrap();
    pinned.unpin().await.unwrap();

    run(
        &db,
        "CREATE FUNCTION uuid_generate_v4() RETURNS int VOLATILE LANGUAGE sql AS 'SELECT 1'",
    )
    .await
    .unwrap();
    let pinned = db.pinned_protected(Protection::ReadOnly).await.unwrap();
    let error = run(&pinned, uuids).await.unwrap_err();
    assert!(matches!(error, Error::Refused(_)), "{error:?}");
    pinned.unpin().await.unwrap();
    run(&db, "DROP FUNCTION uuid_generate_v4()").await.unwrap();
}

/// These pass the guard and it is the database that turns them down.
#[tokio::test]
async fn the_database_refuses_writes_of_a_read_only_session() {
    for site in sites("engine").await {
        let mut writes = vec![];
        if site.postgres {
            writes.push("WITH a AS (DELETE FROM guarded RETURNING id) SELECT * FROM a");
            writes.push("SELECT * INTO copied FROM guarded");
            writes.push("SELECT id FROM guarded FOR UPDATE");
            writes.push("EXPLAIN ANALYZE SELECT * INTO copied FROM guarded");
        } else {
            writes.push("WITH a AS (SELECT 1) DELETE FROM guarded");
            writes.push("WITH a AS (SELECT 2) INSERT INTO guarded SELECT 2, 'two'");
        }
        for sql in writes {
            let pinned = site
                .db
                .pinned_protected(Protection::ReadOnly)
                .await
                .unwrap();
            run(&pinned, sql).await.expect_err(sql);
            assert_eq!(pinned.take_refusals().len(), 1, "{sql}");
            pinned.unpin().await.unwrap();
            assert_eq!(count(&site.db).await, 1, "{sql}");
        }
        for sql in [
            "INSERT INTO guarded VALUES (2, 'two')",
            "DROP TABLE guarded",
        ] {
            let pinned = site
                .db
                .pinned_protected(Protection::ReadOnly)
                .await
                .unwrap();
            let error = run(&pinned, sql).await.expect_err(sql).to_string();
            assert!(error.contains("read-only"), "{error}");
            pinned.unpin().await.unwrap();
        }
        // The handle it came from writes as before.
        run(&site.db, "INSERT INTO guarded VALUES (2, 'two')")
            .await
            .unwrap();
        assert_eq!(count(&site.db).await, 2);
    }
}

#[tokio::test]
async fn a_sandbox_takes_writes_and_leaves_nothing() {
    for site in sites("sandbox").await {
        let pinned = site.db.pinned_protected(Protection::Sandbox).await.unwrap();
        for sql in [
            "INSERT INTO guarded VALUES (2, 'two'), (3, 'three')",
            "UPDATE guarded SET name = upper(name)",
            "DELETE FROM guarded WHERE id = 1",
            "CREATE TABLE extra (id INTEGER)",
            "CREATE UNIQUE INDEX extra_id ON extra (id)",
            "ALTER TABLE extra ADD COLUMN n INTEGER",
            "DROP TABLE extra",
        ] {
            run(&pinned, sql)
                .await
                .unwrap_or_else(|e| panic!("{sql}: {e}"));
        }
        assert_eq!(count(&pinned).await, 2);
        pinned.unpin().await.unwrap();
        assert_eq!(count(&site.db).await, 1);
    }
}

/// The blocks the ORM opens end as they should; the same words sent as SQL are refused.
#[tokio::test]
async fn blocks_of_the_orm_work_in_a_protected_session() {
    for site in sites("blocks").await {
        for protection in BOTH {
            let pinned = site.db.pinned_protected(protection).await.unwrap();
            let line = pinned.savepoint("line").await.unwrap();
            run(&pinned, "SELECT 1").await.unwrap();
            line.rollback_to().await.unwrap();
            line.release().await.unwrap();
            assert_eq!(pinned.take_refusals(), Vec::<String>::new());
            assert_eq!(count(&pinned).await, 1);
            run(&pinned, "RELEASE line").await.expect_err("sent as SQL");
            pinned.unpin().await.unwrap();
        }
    }
}

/// A transaction begun on a protected session is a savepoint of it, and as protected.
#[tokio::test]
async fn a_transaction_inside_a_protected_session_is_as_protected() {
    for site in sites("nested").await {
        let mut refused = vec!["COMMIT", "ROLLBACK", "END", "SAVEPOINT mine", "BEGIN"];
        if site.postgres {
            refused.push("SELECT setval('guarded_id', 9)");
            refused.push("SELECT pg_advisory_lock(1)");
            refused.push("SET default_transaction_read_only = off");
            refused.push("DO $$ BEGIN END $$");
        } else {
            refused.push("PRAGMA query_only = 0");
            refused.push("ATTACH ':memory:' AS other");
        }
        for protection in BOTH {
            for sql in &refused {
                let pinned = site.db.pinned_protected(protection).await.unwrap();
                let tx = pinned.begin().await.unwrap();
                let error = raw::execute(sql).run().on(&tx).await.expect_err(sql);
                assert!(matches!(error, Error::Refused(_)), "{sql}: {error:?}");
                assert_eq!(pinned.take_refusals().len(), 1, "{sql}");
                tx.commit().await.unwrap();

                let tx = pinned.begin().await.unwrap();
                let inner = tx.begin_savepoint().await.unwrap();
                let error = raw::execute(sql).run().on(&inner).await.expect_err(sql);
                assert!(matches!(error, Error::Refused(_)), "{sql}: {error:?}");
                inner.rollback().await.unwrap();
                drop(tx);

                assert_eq!(pinned.protection_lost(), None, "{sql}");
                assert_eq!(count(&pinned).await, 1, "{sql}");
                pinned.unpin().await.unwrap();
            }
        }

        let pinned = site
            .db
            .pinned_protected(Protection::ReadOnly)
            .await
            .unwrap();
        let tx = pinned.begin().await.unwrap();
        raw::execute("DELETE FROM guarded")
            .run()
            .on(&tx)
            .await
            .expect_err("a write");
        tx.commit().await.ok();
        pinned.unpin().await.unwrap();
        assert_eq!(count(&site.db).await, 1);

        let pinned = site.db.pinned_protected(Protection::Sandbox).await.unwrap();
        let tx = pinned.begin().await.unwrap();
        raw::execute("DELETE FROM guarded")
            .run()
            .on(&tx)
            .await
            .unwrap();
        tx.commit().await.unwrap();
        assert_eq!(count(&pinned).await, 0);
        // A read-only block ends with its savepoint; the session goes on.
        if site.postgres {
            let tx = pinned
                .begin_with(TxOptions::new().read_only())
                .await
                .unwrap();
            raw::execute("SELECT 1").run().on(&tx).await.unwrap();
            tx.commit().await.unwrap();
        }
        run(&pinned, "INSERT INTO guarded VALUES (7, 'seven')")
            .await
            .unwrap();
        assert_eq!(pinned.protection_lost(), None);
        pinned.unpin().await.unwrap();
        assert_eq!(count(&site.db).await, 1);
    }
}

/// `OR ROLLBACK` ends the transaction from inside a permitted statement.
#[tokio::test]
async fn a_session_whose_transaction_ended_runs_nothing_more() {
    for site in sites("ended").await {
        if site.postgres {
            continue;
        }
        let pinned = site.db.pinned_protected(Protection::Sandbox).await.unwrap();
        run(
            &pinned,
            "INSERT OR ROLLBACK INTO guarded VALUES (1, 'again')",
        )
        .await
        .unwrap_err();
        assert!(pinned.protection_lost().is_some());
        for sql in ["INSERT INTO guarded VALUES (5, 'five')", "SELECT 1"] {
            let error = run(&pinned, sql).await.unwrap_err();
            assert!(matches!(error, Error::Refused(_)), "{error:?}");
        }
        let _ = pinned.unpin().await;
        assert_eq!(count(&site.db).await, 1);
    }
}

/// A function the guard cannot see through (declared stable) ends the server process.
#[tokio::test]
async fn a_lost_connection_stops_a_postgres_session() {
    let Some(db) = postgres("lost").await else {
        return;
    };
    seed(&db).await;
    let pinned = db.pinned_protected(Protection::ReadOnly).await.unwrap();
    let (pid,): (i32,) = raw::query("SELECT pg_backend_pid()")
        .one()
        .on(&pinned)
        .await
        .unwrap();
    run(&db, &format!("SELECT pg_terminate_backend({pid})"))
        .await
        .unwrap();
    run(&pinned, "SELECT 1").await.unwrap_err();
    assert!(pinned.protection_lost().is_some());
    let error = run(&pinned, "SELECT 1").await.unwrap_err();
    assert!(matches!(error, Error::Refused(_)), "{error:?}");
    let _ = pinned.unpin().await;
}

#[tokio::test]
async fn backslashes_are_refused_when_strings_are_not_standard() {
    let Ok(url) = common::pg_server_url() else {
        return;
    };
    let db = Db::connect_with(
        ConnectOptions::new(url).session_variable("standard_conforming_strings", SessionValue::Off),
    )
    .await
    .unwrap();
    let pinned = db.pinned_protected(Protection::ReadOnly).await.unwrap();
    let error = run(&pinned, "SELECT '\\''; COMMIT; --'").await.unwrap_err();
    assert!(matches!(error, Error::Refused(_)), "{error:?}");
    run(&pinned, "SELECT 'plain'").await.unwrap();
    pinned.unpin().await.unwrap();
}

async fn insert(tx: &impl loco_orm::Transact) -> loco_orm::Result<u64> {
    raw::execute("INSERT INTO guarded VALUES (7, 'seven')")
        .run()
        .on(tx)
        .await
}

/// `begin` on a protected handle is a savepoint of the session's transaction, at any depth.
#[tokio::test]
async fn a_transaction_begun_in_a_sandbox_stays_in_it() {
    for site in sites("begun").await {
        let pinned = site.db.pinned_protected(Protection::Sandbox).await.unwrap();
        let started = std::time::Instant::now();

        let tx = pinned.begin().await.unwrap();
        insert(&tx).await.unwrap();
        // Nothing commits, so what waits for the commit never runs.
        let committed = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let ran = std::sync::Arc::clone(&committed);
        tx.after_commit(move || ran.store(true, std::sync::atomic::Ordering::Relaxed));
        // On another handle of the same session, while the first is open.
        let other = pinned.clone();
        let inner = other.begin().await.unwrap();
        inner.rollback().await.unwrap();
        let state = tx.handle();
        tx.commit().await.unwrap();
        assert_eq!(state.state(), loco_orm::TransactionState::Committed);
        assert_eq!(count(&pinned).await, 2);

        let tx = pinned.begin().await.unwrap();
        run(&pinned, "DELETE FROM guarded").await.unwrap();
        tx.rollback().await.unwrap();
        assert_eq!(count(&pinned).await, 2);

        let tx = pinned.begin().await.unwrap();
        run(&pinned, "DELETE FROM guarded").await.unwrap();
        drop(tx);
        assert_eq!(count(&pinned).await, 2);

        let tx = pinned.begin().await.unwrap();
        run(&pinned, "DELETE FROM guarded").await.unwrap();
        tx.set_rollback_only();
        assert!(matches!(tx.commit().await, Err(Error::RolledBack)));
        assert_eq!(count(&pinned).await, 2);

        pinned
            .scope(async {
                loco_orm::transaction(async |_| run(&pinned, "DELETE FROM guarded").await).await?;
                let db = loco_orm::Current::db().unwrap();
                let tx = db.begin().await?;
                insert(&tx).await?;
                tx.commit().await
            })
            .await
            .unwrap();
        assert_eq!(count(&pinned).await, 1);

        // Another connection would wait for the lock this one holds.
        assert!(started.elapsed() < std::time::Duration::from_secs(4));
        assert_eq!(pinned.take_refusals(), Vec::<String>::new());
        pinned.unpin().await.unwrap();
        assert!(!committed.load(std::sync::atomic::Ordering::Relaxed));
        assert_eq!(count(&site.db).await, 1);
        let (name,): (String,) = raw::query("SELECT name FROM guarded")
            .one()
            .on(&site.db)
            .await
            .unwrap();
        assert_eq!(name, "one");
    }
}

#[tokio::test]
async fn a_transaction_begun_in_a_read_only_session_cannot_write() {
    for site in sites("begun_ro").await {
        let pinned = site
            .db
            .pinned_protected(Protection::ReadOnly)
            .await
            .unwrap();
        let tx = pinned.begin().await.unwrap();
        insert(&tx).await.unwrap_err();
        tx.rollback().await.unwrap();
        assert!(!pinned.take_refusals().is_empty());
        let tx = pinned.begin().await.unwrap();
        assert_eq!(count(&pinned).await, 1);
        tx.commit().await.unwrap();
        pinned.unpin().await.unwrap();
        assert_eq!(count(&site.db).await, 1);
    }
}

/// The pool behind the session gives out no other connection, before or after its end; the
/// handle the session was made from is not affected once it is over.
#[tokio::test]
async fn a_protected_session_takes_no_second_connection() {
    for site in sites("second").await {
        for protection in BOTH {
            let pinned = site.db.pinned_protected(protection).await.unwrap();
            let error = pinned.acquire().await.err().expect("a second connection");
            assert!(matches!(error, Error::Refused(_)), "{error:?}");
            assert_eq!(pinned.take_refusals().len(), 1);
            // A replica reads what the session wrote.
            if protection == Protection::Sandbox {
                insert(&pinned).await.unwrap();
                let (n,): (i64,) = raw::query("SELECT count(*) FROM guarded")
                    .one()
                    .on(&pinned.replica())
                    .await
                    .unwrap();
                assert_eq!(n, 2);
            }
            let kept = pinned.clone();
            pinned.unpin().await.unwrap();
            if site.postgres || site._dir.is_some() {
                assert!(matches!(kept.begin().await, Err(Error::Refused(_))));
                assert!(run(&kept, "DELETE FROM guarded").await.is_err());
            }
            drop(kept);
            site.db.acquire().await.unwrap();
            assert_eq!(count(&site.db).await, 1);
        }
        // Dropped without `unpin`.
        drop(site.db.pinned_protected(Protection::Sandbox).await.unwrap());
        run(&site.db, "UPDATE guarded SET name = 'two'")
            .await
            .unwrap();
    }
}
