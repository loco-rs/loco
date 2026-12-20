//! Reflection round trip (RF, D978, SPEC §10.9): a table holding every column type is
//! built with the migration DSL, dumped (`Db::dump_schema`), and the dump's source is
//! loaded into an empty database; dumping that gives the same `SchemaDump`, the same
//! text, and the same `DbTable`s. The dump source of each dialect is committed as
//! `tests/rf_reflect_roundtrip/schema_<dialect>.rs`: this test compiles that file as the
//! loader (Rails' `schema.rb` load) and checks the committed text is what the dump
//! renders. `BLESS_RF_DUMP=1` rewrites the files. SQLite always; PostgreSQL when
//! `ORM_PG_URL` is set. `docs/guide/querying.md` §310.

// Tests fail by panicking.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::migrate::{Change, DumpOptions, Migrations, Migrator, Schema};
use loco_orm::prelude::*;
use loco_orm::raw;

#[path = "../rf_reflect_roundtrip/schema_pg.rs"]
mod loaded_pg;
#[path = "../rf_reflect_roundtrip/schema_sqlite.rs"]
mod loaded_sqlite;

/// Every column type both dialects have, plus a default, a limit, a null and an index each.
fn common(t: &mut loco_orm::migrate::TableBuilder) {
    t.boolean("c_bool").default(true);
    t.small_integer("c_small").null();
    t.integer("c_int").default(7);
    t.bigint("c_big").null();
    t.float("c_float").null();
    t.double("c_double").null();
    t.string("c_string").limit(40).default("anon");
    t.string("c_string_free").null();
    t.text("c_text").null();
    t.binary("c_binary").null();
    t.date("c_date").null();
    t.time("c_time").null();
    t.datetime("c_datetime").null();
    t.timestamp("c_timestamp").null();
    t.decimal("c_decimal", 10, 2).null();
    t.decimal_unbounded("c_decimal_free").null();
    t.uuid("c_uuid").null();
    t.jsonb("c_json").null();
    t.string("c_indexed").null().index();
}

struct SqliteSource;

impl Change for SqliteSource {
    fn change(&self, s: &mut Schema) {
        s.create_table("rf_all_types", |t| {
            t.id();
            common(t);
        });
    }
}

struct PgSource;

impl Change for PgSource {
    fn change(&self, s: &mut Schema) {
        s.create_table("rf_all_types", |t| {
            t.id();
            common(t);
            t.xml("p_xml").null();
            t.int4range("p_int4range").null();
            t.int8range("p_int8range").null();
            t.numrange("p_numrange").null();
            t.daterange("p_daterange").null();
            t.tsrange("p_tsrange").null();
            t.tstzrange("p_tstzrange").null();
            t.tsvector("p_tsvector").null();
            t.bit_unsized("p_bit").null();
            t.bit_varying_unsized("p_varbit").null();
            t.point("p_point").null();
            t.line("p_line").null();
            t.lseg("p_lseg").null();
            t.box_("p_box").null();
            t.path("p_path").null();
            t.polygon("p_polygon").null();
            t.circle("p_circle").null();
            t.money("p_money").null();
            t.interval("p_interval").null();
            t.oid("p_oid").null();
            t.inet("p_inet").null();
            t.cidr("p_cidr").null();
            t.macaddr("p_macaddr").null();
        });
    }
}

/// The committed dump source, loaded.
struct Loaded(fn(&mut Schema));

impl Change for Loaded {
    fn change(&self, s: &mut Schema) {
        (self.0)(s);
    }
}

async fn fresh(url: &str) -> Result<Db> {
    let db = Db::connect(url).await?;
    for table in ["rf_all_types", "schema_migrations"] {
        raw::execute(&format!("DROP TABLE IF EXISTS {table}"))
            .run()
            .on(&db)
            .await?;
    }
    Ok(db)
}

fn opts() -> DumpOptions {
    DumpOptions::new().only(&["rf_all_types"])
}

/// `cargo fmt` drops the blank line the dump leaves before the closing brace of `schema`; compare
/// without it so a formatted committed file still matches (b157 `cargo fmt --all`, ae34d1c34).
fn fmt_insensitive(text: &str) -> String {
    text.replace("\n\n}\n", "\n}\n")
}

async fn round_trip(
    url: &str,
    source: impl Change + 'static,
    loader: fn(&mut Schema),
    committed: &str,
    file: &str,
) -> Result<()> {
    let db = fresh(url).await?;
    Migrator::new(
        &db,
        Migrations::new().add(20_250_101_000_001, "all_types", source),
    )
    .up()
    .await?;
    let mut first = db.dump_schema(&opts()).await?;
    // Extensions belong to the database, not to this table; other tests leave some behind.
    first.extensions.clear();
    let text = first.render();
    if std::env::var_os("BLESS_RF_DUMP").is_some() {
        std::fs::write(
            format!(
                "{}/tests/rf_reflect_roundtrip/{file}",
                env!("CARGO_MANIFEST_DIR")
            ),
            &text,
        )
        .unwrap();
        return Ok(());
    }
    assert!(
        fmt_insensitive(&text) == fmt_insensitive(committed),
        "the dump differs from tests/rf_reflect_roundtrip/{file} (BLESS_RF_DUMP=1 rewrites it):\n{text}"
    );

    // Load the dump into an empty database and read it back.
    let db2 = fresh(url).await?;
    Migrator::new(
        &db2,
        Migrations::new().add(20_250_101_000_002, "load_dump", Loaded(loader)),
    )
    .up()
    .await?;
    let mut second = db2.dump_schema(&opts()).await?;
    second.extensions.clear();
    // Rails' sqlite3 adapter reads `smallint` as a plain `integer` and dumps it so (D2616): the
    // reloaded table has no smallint.
    if url.starts_with("sqlite") {
        for table in &mut first.tables {
            for column in &mut table.columns {
                if column.ty == loco_orm::reflect::DbColumnType::SmallInt {
                    column.ty = loco_orm::reflect::DbColumnType::Integer;
                    "INTEGER".clone_into(&mut column.sql_type);
                }
            }
        }
    }
    assert_eq!(
        first.tables, second.tables,
        "tables differ after the round trip"
    );
    assert_eq!(text, second.render(), "text differs after the round trip");
    assert_eq!(first, second);
    // Dumping twice is stable.
    let mut third = db2.dump_schema(&opts()).await?;
    third.extensions.clear();
    assert_eq!(second, third);
    for table in ["rf_all_types", "schema_migrations"] {
        raw::execute(&format!("DROP TABLE IF EXISTS {table}"))
            .run()
            .on(&db2)
            .await?;
    }
    Ok(())
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    round_trip(
        "sqlite::memory:",
        SqliteSource,
        loaded_sqlite::schema,
        include_str!("../rf_reflect_roundtrip/schema_sqlite.rs"),
        "schema_sqlite.rs",
    )
    .await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_test_url() else {
        eprintln!("rf_reflect_roundtrip: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    round_trip(
        &url,
        PgSource,
        loaded_pg::schema,
        include_str!("../rf_reflect_roundtrip/schema_pg.rs"),
        "schema_pg.rs",
    )
    .await
}
