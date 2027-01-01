//! What `Db::dump_schema` writes for objects a migration made with raw SQL or with types of its
//! own, one defect a test. `st_schema_round_trip` loads such dumps.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use super::common::{self, F};

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::{DumpOptions, Migrations, Migrator, SchemaDump};
use loco_orm::{raw, Db, Dialect};

async fn run(db: &Db, sql: &str) {
    raw::execute(sql).run().on(db).await.unwrap();
}

async fn dump(db: &Db, statements: &[&str]) -> (SchemaDump, String) {
    for sql in statements {
        run(db, sql).await;
    }
    let dump = db.dump_schema(&DumpOptions::default()).await.unwrap();
    let text = dump.render();
    (dump, text)
}

/// `line` is a line of the dump, give or take the indentation.
#[track_caller]
fn has(text: &str, line: &str) {
    assert!(
        text.lines().any(|l| l.trim() == line),
        "no `{line}` in:\n{text}"
    );
}

#[track_caller]
fn in_order(text: &str, parts: &[&str]) {
    let at: Vec<_> = parts
        .iter()
        .map(|p| {
            text.find(p)
                .unwrap_or_else(|| panic!("no `{p}` in:\n{text}"))
        })
        .collect();
    assert!(at.is_sorted(), "{parts:?} out of order in:\n{text}");
}

#[tokio::test]
async fn sqlite_keeps_unique_constraints() {
    let db = common::sqlite().await;
    let (_, text) = dump(
        &db,
        &[
            "CREATE TABLE u (id INTEGER PRIMARY KEY, a VARCHAR(5) UNIQUE, c TEXT UNIQUE)",
            "CREATE TABLE w (id INTEGER PRIMARY KEY, c TEXT, CONSTRAINT named UNIQUE (c))",
            "CREATE TABLE v (id INTEGER PRIMARY KEY, b TEXT, c TEXT, UNIQUE (b, c))",
        ],
    )
    .await;
    has(&text, "t.string(\"a\").limit(5).null().unique();");
    has(&text, "t.text(\"c\").null().unique();");
    has(
        &text,
        "s.execute(\"CREATE TABLE w (id INTEGER PRIMARY KEY, c TEXT, CONSTRAINT named UNIQUE (c))\");",
    );
    has(
        &text,
        "s.execute(\"CREATE TABLE v (id INTEGER PRIMARY KEY, b TEXT, c TEXT, UNIQUE (b, c))\");",
    );
}

#[tokio::test]
async fn sqlite_keeps_smallint_and_inline_checks() {
    let db = common::sqlite().await;
    let (_, text) = dump(
        &db,
        &["CREATE TABLE k (id INTEGER PRIMARY KEY, a smallint, \
           b TEXT CHECK (b <> 'z') CHECK (b <> 'y'), CHECK (a > 1), CONSTRAINT c CHECK (a > 0))"],
    )
    .await;
    has(&text, "t.small_integer(\"a\").null();");
    has(
        &text,
        "t.text(\"b\").null().check(\"(b <> 'z') AND (b <> 'y')\");",
    );
    has(&text, "t.check_constraint(\"c\", \"a > 0\");");
}

#[tokio::test]
async fn sqlite_writes_what_the_dsl_cannot_say_as_sql() {
    let db = common::sqlite().await;
    let strict = "CREATE TABLE s (a INT NOT NULL, b ANY) STRICT";
    let trigger = "CREATE TRIGGER s_t AFTER INSERT ON s BEGIN SELECT 1; END";
    let (_, text) = dump(&db, &[strict, "CREATE INDEX s_a ON s (a)", trigger]).await;
    has(&text, &format!("s.execute(\"{strict}\");"));
    has(&text, "s.execute(\"CREATE INDEX s_a ON s (a)\");");
    has(&text, &format!("s.execute(\"{trigger}\");"));
    in_order(
        &text,
        &["CREATE TABLE s", "CREATE INDEX s_a", "CREATE TRIGGER"],
    );
}

async fn wide_integer_defaults(db: Db) {
    let (_, text) = dump(
        &db,
        &[
            "CREATE TABLE w (id bigint PRIMARY KEY, a bigint DEFAULT 2147483647, \
           b bigint DEFAULT 2147483648, c bigint DEFAULT -5000000000)",
        ],
    )
    .await;
    has(&text, "t.bigint(\"a\").null().default(2147483647);");
    has(&text, "t.bigint(\"b\").null().default(2147483648_i64);");
    has(&text, "t.bigint(\"c\").null().default(-5000000000_i64);");
}

async fn a_composite_key_is_written_once(db: Db) {
    let (_, text) = dump(
        &db,
        &["CREATE TABLE ck (a bigint NOT NULL, b bigint NOT NULL, PRIMARY KEY (a, b))"],
    )
    .await;
    assert_eq!(text.matches("primary_key").count(), 1, "{text}");
    has(&text, "t.primary_key([\"a\", \"b\"]);");
}

/// `b_view` reads `z_view`, which has a column alias, an alias in quotes and an ` as ` in a string.
async fn views_come_whole_and_in_order(db: Db) {
    let (dump, text) = dump(
        &db,
        &[
            "CREATE TABLE vt (id bigint PRIMARY KEY, name text)",
            "CREATE VIEW z_view AS SELECT id AS n, name AS \"as\", 'a as b' AS c FROM vt",
            "CREATE VIEW b_view (p, q) AS SELECT n, c FROM z_view",
        ],
    )
    .await;
    in_order(
        &text,
        &["\"vt\"", "create_view(\"z_view\"", "create_view(\"b_view\""],
    );
    let sql = &dump.views.iter().find(|v| v.name == "z_view").unwrap().sql;
    assert!(sql.to_uppercase().starts_with("SELECT"), "{sql}");
    assert!(sql.contains("'a as b'"), "{sql}");
    run(&db, "DROP VIEW b_view").await;
    run(&db, "DROP VIEW z_view").await;
    for name in ["z_view", "b_view"] {
        let sql = &dump.views.iter().find(|v| v.name == name).unwrap().sql;
        run(&db, &format!("CREATE VIEW {name} AS {sql}")).await;
    }
    raw::query::<(i64,)>("SELECT count(p) FROM b_view WHERE q = 'a as b'")
        .one()
        .on(&db)
        .await
        .unwrap();
}

/// An app sees the ORM as `loco_rs::orm`.
async fn the_crate_path_is_an_option(db: Db) {
    let options = DumpOptions::default().crate_path("loco_rs::orm");
    let text = db.dump_schema(&options).await.unwrap().render();
    has(&text, "use loco_rs::orm::migrate::prelude::*;");
    assert!(!text.contains("loco_orm"), "{text}");
}

/// The migrations recorded as applied, and none when the ledger is gone.
async fn the_versions_are_named(db: Db) {
    let table = |s: &mut Schema| {
        s.create_table("vn", |t| {
            t.id();
        });
    };
    let migrations = Migrations::new().add(7, "vn", F(table));
    Migrator::new(&db, migrations).up().await.unwrap();
    let options = DumpOptions::default().versions();
    let dump = db.dump_schema(&options).await.unwrap();
    assert_eq!(dump.versions, Some(vec![7]));
    has(&dump.render(), "s.versions([");
    run(&db, "DELETE FROM schema_migrations").await;
    let dump = db.dump_schema(&options).await.unwrap();
    assert_eq!(dump.versions, None);
    assert!(!dump.render().contains("s.versions("));
}

#[tokio::test]
async fn pg_types_come_before_the_tables_that_use_them() {
    let Some(db) = common::pg("st_sd_types").await else {
        return;
    };
    let (_, text) = dump(
        &db,
        &[
            "CREATE TYPE zip AS (code text)",
            "CREATE DOMAIN a_place AS zip",
            "CREATE TYPE span AS RANGE (subtype = float8)",
            "CREATE TABLE homes (id bigint PRIMARY KEY, z zip, p a_place, s span, many zip[])",
        ],
    )
    .await;
    in_order(
        &text,
        &[
            "CREATE TYPE zip",
            "CREATE DOMAIN a_place",
            "create_table(\"homes\"",
        ],
    );
    in_order(&text, &["CREATE TYPE span", "create_table(\"homes\""]);
    has(&text, "t.composite(\"z\", \"zip\").null();");
    has(&text, "t.composite(\"many\", \"zip[]\").null();");
}

#[tokio::test]
async fn pg_sequences_functions_and_triggers_are_dumped() {
    let Some(db) = common::pg("st_sd_objects").await else {
        return;
    };
    let (dump, text) = dump(
        &db,
        &[
            "CREATE SEQUENCE numbers START 1000 INCREMENT 5",
            "CREATE FUNCTION next_number() RETURNS bigint LANGUAGE sql AS $$ SELECT nextval('numbers') $$",
            "CREATE TABLE bills (id bigint PRIMARY KEY, no bigint DEFAULT next_number())",
            "CREATE FUNCTION touch() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN RETURN NEW; END $$",
            "CREATE TRIGGER bills_touch BEFORE UPDATE ON bills FOR EACH ROW EXECUTE FUNCTION touch()",
            "ALTER TABLE bills ENABLE ROW LEVEL SECURITY",
            "CREATE POLICY mine ON bills USING (no > 0)",
        ],
    )
    .await;
    in_order(
        &text,
        &[
            "CREATE SEQUENCE numbers",
            "FUNCTION next_number",
            "create_table(\"bills\"",
            "CREATE TRIGGER bills_touch",
        ],
    );
    assert!(text.contains("CREATE POLICY mine"), "{text}");
    assert!(text.contains("ENABLE ROW LEVEL SECURITY"), "{text}");
    // The other tests' schemas are in this database too, and are named with a schema in front.
    let own: Vec<_> = dump
        .not_dumped
        .iter()
        .filter(|n| !n.starts_with("schema ") && !n.contains('.') || n.contains("st_sd_objects"))
        .collect();
    assert!(own.is_empty(), "{own:?}");
}

#[tokio::test]
async fn pg_names_what_it_cannot_dump() {
    let Some(db) = common::pg("st_sd_cannot").await else {
        return;
    };
    let (dump, text) = dump(
        &db,
        &[
            "CREATE AGGREGATE total(int) (sfunc = int4pl, stype = int)",
            "CREATE COLLATION german (provider = icu, locale = 'de')",
            "CREATE UNLOGGED TABLE quick (id bigserial PRIMARY KEY)",
            "CREATE OPERATOR <<< (leftarg = int, rightarg = int, function = int4lt)",
            "CREATE TABLE less (a int CONSTRAINT less_check CHECK (a <<< 1), b bool DEFAULT (1 <<< 2), c int)",
            "CREATE INDEX less_index ON less ((a <<< 2))",
            "CREATE INDEX less_plain ON less (c)",
            "CREATE VIEW less_view AS SELECT a <<< 1 AS x FROM less",
            "CREATE VIEW less_again AS SELECT x FROM less_view",
        ],
    )
    .await;
    let named = |name: &str| dump.not_dumped.iter().any(|n| n.contains(name));
    for name in [
        "UNLOGGED of table quick",
        "operator <<<",
        "less_check",
        "default",
        "less_index",
        "less_view",
        "less_again",
    ] {
        assert!(named(name), "{name}: {:?}", dump.not_dumped);
        assert!(!text.contains(name), "{name}\n{text}");
    }
    assert!(!text.contains("<<<"), "{text}");
    // These are written.
    for (kind, name) in [
        ("aggregate ", "total(integer)"),
        ("collation ", "german"),
        ("index ", "less_plain"),
    ] {
        let whole = format!("{kind}{name}");
        assert!(
            !dump.not_dumped.iter().any(|n| n.starts_with(&whole)),
            "{whole}: {:?}",
            dump.not_dumped
        );
        assert!(text.contains(name), "{name}\n{text}");
    }
}

/// Tables that need the DSL's keys changed: what they say stands before the foreign keys that use
/// the keys.
#[tokio::test]
async fn pg_keeps_what_a_key_says() {
    let Some(db) = common::pg("st_sd_keys").await else {
        return;
    };
    let (dump, text) = dump(
        &db,
        &[
            "CREATE TABLE inc (id bigint, note text, code int, \
             CONSTRAINT inc_pkey PRIMARY KEY (id) INCLUDE (note), \
             CONSTRAINT inc_code UNIQUE (code) INCLUDE (note))",
            "CREATE TABLE late (id bigint CONSTRAINT late_id PRIMARY KEY DEFERRABLE INITIALLY DEFERRED)",
            "CREATE TABLE uses (id bigint PRIMARY KEY, inc_id bigint REFERENCES inc (id))",
        ],
    )
    .await;
    has(
        &text,
        "s.execute(\"ALTER TABLE inc DROP CONSTRAINT inc_pkey, \
         ADD CONSTRAINT inc_pkey PRIMARY KEY (id) INCLUDE (note)\");",
    );
    has(
        &text,
        "s.execute(\"ALTER TABLE late DROP CONSTRAINT late_pkey, \
         ADD CONSTRAINT late_id PRIMARY KEY (id) DEFERRABLE INITIALLY DEFERRED\");",
    );
    assert_eq!(text.matches("inc_code").count(), 1, "{text}");
    in_order(&text, &["INCLUDE (note)", "foreign_key"]);
    assert_eq!(own(&dump, "constraint inc"), [""; 0]);
}

#[tokio::test]
async fn pg_keeps_the_settings_of_columns() {
    let Some(db) = common::pg("st_sd_columns").await else {
        return;
    };
    let (_, text) = dump(
        &db,
        &[
            "CREATE TABLE o (id bigint PRIMARY KEY, body text, n numeric(4,-2), price int)",
            "ALTER TABLE o ALTER COLUMN body SET COMPRESSION pglz",
            "ALTER TABLE o ALTER COLUMN price SET (n_distinct = 7)",
            "ALTER TABLE o SET (toast.autovacuum_enabled = false)",
            "CREATE INDEX o_twice ON o ((price * 2))",
            "ALTER INDEX o_twice ALTER COLUMN 1 SET STATISTICS 50",
            "CREATE VIEW ov AS SELECT id, price FROM o",
            "ALTER VIEW ov ALTER COLUMN price SET DEFAULT 5",
            "CREATE TABLE before (id bigserial PRIMARY KEY, k bigint GENERATED ALWAYS AS IDENTITY)",
            "ALTER TABLE before RENAME TO behind",
        ],
    )
    .await;
    for sql in [
        "ALTER TABLE o ALTER COLUMN body SET COMPRESSION pglz",
        "ALTER TABLE o ALTER COLUMN price SET (n_distinct = '7')",
        "ALTER TABLE o SET (toast.autovacuum_enabled = 'false')",
        "ALTER INDEX o_twice ALTER COLUMN 1 SET STATISTICS 50",
        "ALTER VIEW ov ALTER COLUMN price SET DEFAULT 5",
        "ALTER SEQUENCE before_id_seq OWNED BY \\\"behind\\\".\\\"id\\\"",
        "ALTER SEQUENCE behind_k_seq RENAME TO \\\"before_k_seq\\\"",
    ] {
        has(&text, &format!("s.execute(\"{sql}\");"));
    }
    assert!(!text.contains("pg_attver"), "{text}");
    assert!(text.contains("\"numeric(4,-2)\""), "{text}");
}

#[tokio::test]
async fn pg_keeps_every_comment() {
    let Some(db) = common::pg("st_sd_comments").await else {
        return;
    };
    let (_, text) = dump(
        &db,
        &[
            "CREATE TABLE a (id bigserial PRIMARY KEY, x int, y int)",
            "CREATE TABLE enum (id bigint PRIMARY KEY, \
             a_id bigint CONSTRAINT enum_a REFERENCES a (id))",
            "CREATE RULE keep AS ON DELETE TO a DO INSTEAD NOTHING",
            "CREATE STATISTICS a_xy ON x, y FROM a",
            "CREATE TYPE pair AS (one int, two int)",
            "CREATE SEQUENCE free",
            "COMMENT ON CONSTRAINT enum_a ON enum IS 'fk'",
            "COMMENT ON RULE keep ON a IS 'rule'",
            "COMMENT ON STATISTICS a_xy IS 'stat'",
            "COMMENT ON COLUMN pair.two IS 'second'",
            "COMMENT ON SEQUENCE free IS 'loose'",
            "COMMENT ON SEQUENCE a_id_seq IS 'owned'",
        ],
    )
    .await;
    for comment in ["'fk'", "'rule'", "'stat'", "'second'", "'loose'", "'owned'"] {
        assert_eq!(
            text.matches(&format!(" IS {comment}")).count(),
            1,
            "{comment} in:\n{text}"
        );
    }
}

#[tokio::test]
async fn pg_names_lost_privileges_and_inheritance() {
    let Some(db) = common::pg("st_sd_grants").await else {
        return;
    };
    let (dump, _) = dump(
        &db,
        &[
            "CREATE TABLE plain (id bigint PRIMARY KEY)",
            "CREATE TABLE open (id bigint PRIMARY KEY, x int)",
            "GRANT SELECT ON open TO PUBLIC",
            "GRANT UPDATE (x) ON open TO PUBLIC",
            "CREATE FUNCTION f() RETURNS int LANGUAGE sql AS 'SELECT 1'",
            "REVOKE EXECUTE ON FUNCTION f() FROM PUBLIC",
            "CREATE TABLE child (y int) INHERITS (plain)",
            "CREATE TABLE other (y int) INHERITS (plain)",
            "ALTER TABLE other ALTER COLUMN id SET DEFAULT 5",
        ],
    )
    .await;
    for name in [
        "privileges on table open",
        "privileges on column open.x",
        "privileges on function f()",
        "inheritance of the columns of table other",
    ] {
        assert!(
            dump.not_dumped.iter().any(|n| n == name),
            "{name} in {:?}",
            dump.not_dumped
        );
    }
    for table in ["table plain", "table child"] {
        assert!(!dump.not_dumped.iter().any(|n| n.ends_with(table)));
    }
}

#[tokio::test]
async fn pg_writes_an_empty_enum() {
    let Some(db) = common::pg("st_sd_empty").await else {
        return;
    };
    let (_, text) = dump(&db, &["CREATE TYPE nothing AS ENUM ()"]).await;
    has(&text, r#"s.execute("CREATE TYPE \"nothing\" AS ENUM ()");"#);
}

#[tokio::test]
async fn sqlite_keeps_the_name_of_a_primary_key() {
    let db = common::sqlite().await;
    let named = "CREATE TABLE p (a INTEGER, b TEXT, CONSTRAINT \\\"p key\\\" PRIMARY KEY (a, b))";
    let (_, text) = dump(&db, &[&named.replace('\\', "")]).await;
    has(&text, &format!("s.execute(\"{named}\");"));
}

/// `a.b` in quotes is one name.
async fn a_name_may_hold_a_dot(db: Db) {
    let (_, text) = dump(
        &db,
        &[
            "CREATE TABLE \"a.b\" (id bigint PRIMARY KEY, n int)",
            "CREATE INDEX dotted ON \"a.b\" (n)",
            "CREATE TABLE plain (id bigint PRIMARY KEY, \
             other bigint REFERENCES \"a.b\" (id))",
        ],
    )
    .await;
    assert!(text.contains("\"\\\"a.b\\\"\""), "{text}");
    assert!(!text.contains("\"a.b\""), "{text}");
}

fn own(dump: &SchemaDump, word: &str) -> Vec<String> {
    dump.not_dumped
        .iter()
        .filter(|n| n.contains(word))
        .cloned()
        .collect()
}

macro_rules! both {
    ($($name:ident $schema:literal),* $(,)?) => {
        mod sqlite {
            $(#[tokio::test]
            async fn $name() {
                super::$name(super::common::sqlite().await).await;
            })*
        }
        mod pg {
            $(#[tokio::test]
            async fn $name() {
                if let Some(db) = super::common::pg($schema).await {
                    assert_eq!(db.dialect(), super::Dialect::Postgres);
                    super::$name(db).await;
                }
            })*
        }
    };
}

both! {
    wide_integer_defaults "st_sd1",
    a_whole_number_default_stays_as_written "st_sd_whole",
    a_composite_key_is_written_once "st_sd2",
    a_name_may_hold_a_dot "st_sd_dots",
    views_come_whole_and_in_order "st_sd3",
    the_crate_path_is_an_option "st_sd4",
    the_versions_are_named "st_sd5",
}

/// The extension is set by hand: one made in the shared database would be in every other dump.
#[tokio::test]
async fn pg_makes_the_schema_an_extension_is_in() {
    let Some(db) = common::pg("st_sd_extension").await else {
        return;
    };
    let (mut written, _) = dump(&db, &["CREATE TABLE a (id bigserial PRIMARY KEY)"]).await;
    written.extensions = vec!["ext.hstore".into(), "citext".into()];
    let text = written.render();
    in_order(
        &text,
        &[
            "s.create_schema_if_not_exists(\"ext\");",
            "s.enable_extension(\"citext\");",
            "s.enable_extension(\"ext.hstore\");",
        ],
    );
}

/// A `bigserial` keeps its sequence whatever the key is, and a column's other sequences are
/// written too.
#[tokio::test]
async fn pg_keeps_the_sequences_of_a_serial_column() {
    let Some(db) = common::pg("st_sd_serial").await else {
        return;
    };
    let (_, text) = dump(
        &db,
        &[
            "CREATE TABLE accounts (account_no bigserial PRIMARY KEY)",
            "CREATE TABLE parts (id bigserial, no bigserial, PRIMARY KEY (id, no))",
            "CREATE TABLE people (id bigserial PRIMARY KEY, no serial)",
            "CREATE SEQUENCE extra INCREMENT BY 5 OWNED BY people.no",
        ],
    )
    .await;
    has(&text, "t.bigserial(\"account_no\").primary_key();");
    has(&text, "t.bigserial(\"id\");");
    has(&text, "t.bigserial(\"no\");");
    has(&text, "t.id();");
    has(&text, "t.serial(\"no\");");
    has(
        &text,
        "s.execute(\"CREATE SEQUENCE extra INCREMENT BY 5\");",
    );
    assert!(text.contains("ALTER SEQUENCE extra OWNED BY"), "{text}");
    assert_eq!(text.matches("SEQUENCE").count(), 2, "{text}");
}

async fn a_whole_number_default_stays_as_written(db: Db) {
    let (_, text) = dump(
        &db,
        &["CREATE TABLE sums (f float DEFAULT 1, g float DEFAULT 1.0)"],
    )
    .await;
    assert!(text.contains(".default_sql(\"1\")"), "{text}");
    assert!(text.contains(".default(1.0)"), "{text}");
}
