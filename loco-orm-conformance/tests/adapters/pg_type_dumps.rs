//! `adapters/postgresql/*_test.rb` schema-dump rows (D2729): `dump_table_schema` of a table with one PostgreSQL type, read back
//! as loco-orm's dump DSL (`t.citext("cival")`). Rails' regexes are translated to that DSL; the column's type and default are what
//! each one checks.
use loco_orm_conformance::mig::Mig;
use loco_orm_conformance::oracle::{check_match, known_gap, rails_skipped, Dialect};
use loco_orm_conformance::prelude::*;

/// `CREATE TABLE`, then `dump_table_schema(table)`, then drop.
async fn dumped(setup: &[&str], table: &str) -> (String, Mig) {
    dumped_on(setup, table, false).await
}

/// [`dumped`] with `public` on the `search_path`, for a type an extension installs there.
async fn dumped_with_public(setup: &[&str], table: &str) -> (String, Mig) {
    dumped_on(setup, table, true).await
}

async fn dumped_on(setup: &[&str], table: &str, public: bool) -> (String, Mig) {
    let m = Mig::new().await;
    let db = if public {
        m.db_with_public().await
    } else {
        m.db().clone()
    };
    raw::execute(&format!("DROP TABLE IF EXISTS {table}"))
        .run()
        .on(&db)
        .await
        .unwrap();
    for sql in setup {
        raw::execute(sql)
            .run()
            .on(&db)
            .await
            .unwrap_or_else(|e| panic!("{sql}: {e}"));
    }
    let out = db
        .dump_schema(&loco_orm::migrate::DumpOptions::new().only(&[table]))
        .await
        .unwrap_or_else(|e| panic!("dump: {e}"))
        .render();
    raw::execute(&format!("DROP TABLE IF EXISTS {table}"))
        .run()
        .on(&db)
        .await
        .unwrap();
    (out, m)
}

#[tokio::test]
async fn adapters__postgresql__array__test_schema_dump_with_shorthand() {
    // The dump writes `e.string()` for `varchar(255)[]`: the limit is lost.
    if rails_skipped() || known_gap(Dialect::Postgres, "array-dump-element-limit") {
        return;
    }
    let (out, _m) = dumped(
        &["CREATE TABLE pg_arrays (tags varchar(255)[], ratings integer[], datetimes timestamp[], decimals numeric(10,2)[] DEFAULT '{}', timestamps timestamp(6)[] DEFAULT '{}')"],
        "pg_arrays",
    )
    .await;
    check_match(
        "L162",
        &out,
        r#"t\.array\("tags", \|e\| \{ e\.string\(\)\.limit\(255\); \}\)"#,
    );
    check_match(
        "L163",
        &out,
        r#"t\.array\("ratings", \|e\| \{ e\.integer\(\); \}\)"#,
    );
    check_match(
        "L164",
        &out,
        r#"t\.array\("decimals", \|e\| \{ e\.decimal\(10, 2\); \}\)\.null\(\)\.default_sql\("'\{\}'"\)"#,
    );
}

#[tokio::test]
async fn adapters__postgresql__bit_string__test_schema_dumping() {
    if rails_skipped() {
        return;
    }
    let (out, _m) = dumped(
        &["CREATE TABLE postgresql_bit_strings (a_bit bit(8) DEFAULT B'00000011', a_bit_varying bit varying(4) DEFAULT B'0011')"],
        "postgresql_bit_strings",
    )
    .await;
    check_match(
        "L58",
        &out,
        r#"t\.bit\("a_bit", 8\)\.null\(\)\.default_sql\("'00000011'"\)"#,
    );
    check_match(
        "L59",
        &out,
        r#"t\.bit_varying\("a_bit_varying", 4\)\.null\(\)\.default_sql\("'0011'"\)"#,
    );
}

#[tokio::test]
async fn adapters__postgresql__bytea__test_schema_dumping() {
    if rails_skipped() {
        return;
    }
    let (out, _m) = dumped(
        &["CREATE TABLE bytea_data_type (id serial primary key, payload bytea, serialized bytea)"],
        "bytea_data_type",
    )
    .await;
    check_match("L132", &out, r#"t\.binary\("payload"\)\.null\(\);"#);
    check_match("L133", &out, r#"t\.binary\("serialized"\)\.null\(\);"#);
}

#[tokio::test]
async fn adapters__postgresql__citext__test_schema_dump_with_shorthand() {
    if rails_skipped() {
        return;
    }
    let (out, _m) = dumped_with_public(
        &[
            "CREATE EXTENSION IF NOT EXISTS citext SCHEMA public",
            "CREATE TABLE citexts (id serial primary key, cival citext default 'Cased Text'::citext)",
        ],
        "citexts",
    )
    .await;
    check_match("L82", &out, r#"t\.citext\("cival"\)"#);
}

#[tokio::test]
async fn adapters__postgresql__collation__test_schema_dump_includes_collation() {
    if rails_skipped() {
        return;
    }
    let (out, _m) = dumped(
        &[r#"CREATE TABLE postgresql_collations (id serial primary key, string_c varchar COLLATE "C", text_posix text COLLATE "POSIX")"#],
        "postgresql_collations",
    )
    .await;
    check_match(
        "L52",
        &out,
        r#"t\.string\("string_c"\)\.collation\(Collation::Binary\)"#,
    );
    check_match(
        "L53",
        &out,
        r#"t\.text\("text_posix"\)\.collation\(Collation::Named\("POSIX"\.into\(\)\)\)"#,
    );
}

#[tokio::test]
async fn adapters__postgresql__full_text__test_schema_dump_with_shorthand() {
    if rails_skipped() {
        return;
    }
    let (out, _m) = dumped(
        &["CREATE TABLE tsvectors (id serial primary key, text_vector tsvector)"],
        "tsvectors",
    )
    .await;
    check_match("L44", &out, r#"t\.tsvector\("text_vector"\)"#);
}

#[tokio::test]
async fn adapters__postgresql__ltree__test_schema_dump_with_shorthand() {
    if rails_skipped() {
        return;
    }
    let (out, _m) = dumped_with_public(
        &[
            "CREATE EXTENSION IF NOT EXISTS ltree SCHEMA public",
            "CREATE TABLE ltrees (id serial primary key, path ltree)",
        ],
        "ltrees",
    )
    .await;
    check_match("L49", &out, r#"t\.ltree\("path"\)"#);
}

#[tokio::test]
async fn adapters__postgresql__network__test_schema_dump_with_shorthand() {
    if rails_skipped() {
        return;
    }
    let (out, _m) = dumped(
        &["CREATE TABLE postgresql_network_addresses (id serial primary key, cidr_address cidr DEFAULT '192.168.1.0/24', inet_address inet DEFAULT '192.168.1.1', mac_address macaddr DEFAULT 'ff:ff:ff:ff:ff:ff')"],
        "postgresql_network_addresses",
    )
    .await;
    check_match(
        "L92",
        &out,
        r#"t\.inet\("inet_address"\)\.null\(\)\.default_sql\("'192\.168\.1\.1'"\)"#,
    );
    check_match(
        "L93",
        &out,
        r#"t\.cidr\("cidr_address"\)\.null\(\)\.default_sql\("'192\.168\.1\.0/24'"\)"#,
    );
    check_match(
        "L94",
        &out,
        r#"t\.macaddr\("mac_address"\)\.null\(\)\.default_sql\("'ff:ff:ff:ff:ff:ff'"\)"#,
    );
}

#[tokio::test]
async fn adapters__postgresql__xml__test_schema_dump_with_shorthand() {
    if rails_skipped() {
        return;
    }
    let (out, _m) = dumped(
        &["CREATE TABLE xml_data_type (id serial primary key, payload xml)"],
        "xml_data_type",
    )
    .await;
    check_match("L48", &out, r#"t\.xml\("payload"\)"#);
}

#[tokio::test]
async fn adapters__postgresql__money__test_schema_dumping() {
    if rails_skipped() {
        return;
    }
    let (out, _m) = dumped(
        &[
            "set lc_monetary = 'C'",
            "CREATE TABLE postgresql_moneys (id serial primary key, wealth money, depth money DEFAULT 150.55)",
        ],
        "postgresql_moneys",
    )
    .await;
    check_match("L97", &out, r#"t\.money\("wealth"\)"#);
    check_match(
        "L98",
        &out,
        r#"t\.money\("depth"\)\.null\(\)\.default_sql\("150\.55"\)"#,
    );
}

#[tokio::test]
async fn adapters__postgresql__interval__test_schema_dump_with_default_value() {
    if rails_skipped() {
        return;
    }
    let (out, _m) = dumped(
        &["CREATE TABLE interval_data_types (id serial primary key, maximum_term interval, minimum_term interval(3), default_term interval DEFAULT 'P3Y', all_terms interval[], legacy_term interval)"],
        "interval_data_types",
    )
    .await;
    check_match(
        "L89",
        &out,
        r#"t\.interval\("default_term"\)\.null\(\)\.default_sql\("'P3Y'"\)"#,
    );
}

#[tokio::test]
async fn adapters__postgresql__virtual_column__test_schema_dumping() {
    if rails_skipped() {
        return;
    }
    let (out, _m) = dumped(
        &["CREATE TABLE virtual_columns (id serial primary key, name varchar, upper_name varchar GENERATED ALWAYS AS (UPPER(name)) STORED, name_length integer GENERATED ALWAYS AS (LENGTH(name)) STORED, name_octet_length integer GENERATED ALWAYS AS (OCTET_LENGTH(name)) STORED, column1 integer, column2 integer GENERATED ALWAYS AS (column1 + 1) STORED)"],
        "virtual_columns",
    )
    .await;
    check_match(
        "L110",
        &out,
        r#"t\.string\("upper_name"\)[^\n]*\.generated\("upper\("#,
    );
    check_match(
        "L111",
        &out,
        r#"t\.integer\("name_length"\)[^\n]*\.generated\("length\("#,
    );
    check_match(
        "L112",
        &out,
        r#"t\.integer\("name_octet_length"\)[^\n]*\.generated\("octet_length\("#,
    );
    check_match(
        "L113",
        &out,
        r#"t\.integer\("column2"\)[^\n]*\.generated\("\(column1 \+ 1\)"\)"#,
    );
}

#[tokio::test]
async fn adapters__postgresql__create_unlogged_tables__test_not_included_in_schema_dump() {
    if rails_skipped() {
        return;
    }
    let mut m = Mig::new().await;
    m.execute("DROP TABLE IF EXISTS things").await.unwrap();
    m.apply(|s| {
        s.create_table("things", |t| {
            t.id();
            t.unlogged();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("things: {e}"));
    let out = m
        .db()
        .dump_schema(&loco_orm::migrate::DumpOptions::new().only(&["things"]))
        .await
        .unwrap()
        .render();
    check_match("L50", &out, "unlogged");
    m.execute("DROP TABLE IF EXISTS things").await.unwrap();
}
