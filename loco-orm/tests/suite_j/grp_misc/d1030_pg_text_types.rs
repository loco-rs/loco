//! D1030: `hstore` (round-trip cycles, `hstore[]`, migration columns), `citext` and bit
//! strings. SQLite refuses every one; behaviour runs on Postgres when `ORM_PG_URL` is set.

#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines
)]

use super::scratch;
use loco_orm::migrate::{Change, Migrations, Migrator, Schema};
use loco_orm::pg::*;
use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::Dialect;

#[model(table_name = "d1030_things")]
pub struct Thing {
    pub id: Id<Thing>,
    pub tags: Option<Hstore>,
    pub payload: Option<HstoreArray>,
    pub label: Option<Citext>,
    pub a_bit: Option<BitString>,
    pub a_bit_varying: Option<BitString>,
}

struct Create;
impl Change for Create {
    fn change(&self, s: &mut Schema) {
        s.enable_extension("hstore");
        s.enable_extension("citext");
        s.create_table("d1030_things", |t| {
            t.id();
            t.hstore("tags").null().default_sql("''");
            t.hstore_array("payload").null();
            t.citext("label").null();
            t.bit("a_bit", 8).null().default_sql("B'00000011'");
            t.bit_varying("a_bit_varying", 4).null();
        });
    }
}

#[tokio::test]
async fn sqlite_refuses() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    raw::execute(
        "CREATE TABLE d1030_things (id INTEGER PRIMARY KEY AUTOINCREMENT, tags TEXT, payload TEXT, \
         label TEXT, a_bit TEXT, a_bit_varying TEXT)",
    )
    .run().on(&db)
    .await?;
    for result in [
        Thing::new()
            .set(Thing::tags, Hstore::new())
            .create()
            .on(&db)
            .await,
        Thing::new()
            .set(Thing::payload, HstoreArray::of([Hstore::new()]))
            .create()
            .on(&db)
            .await,
        Thing::new()
            .set(Thing::label, Citext::new("a"))
            .create()
            .on(&db)
            .await,
        Thing::new()
            .set(Thing::a_bit, BitString::parse("01").unwrap())
            .create()
            .on(&db)
            .await,
    ] {
        let err = result.unwrap_err();
        assert!(matches!(err, Error::Unsupported { .. }), "{err}");
    }
    // Their migration columns are refused too.
    struct Bits;
    impl Change for Bits {
        fn change(&self, s: &mut Schema) {
            s.create_table("d1030_bits", |t| {
                t.id();
                t.bit("b", 8);
            });
        }
    }
    let err = Migrator::new(&db, Migrations::new().add(20_261_030_000_001, "bits", Bits))
        .up()
        .await
        .unwrap_err();
    assert!(matches!(err, Error::Unsupported { .. }), "{err}");
    Ok(())
}

static SERIAL: scratch::Serial = scratch::Serial::new("d1030_pg_text_types_SERIAL");

/// The shared tables are rebuilt per test, so the Postgres tests take turns.
async fn pg() -> Result<Option<(Db, scratch::SerialGuard)>> {
    let guard = SERIAL.lock().await;
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("d1030: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(None);
    };
    let db = Db::connect(&url).await?;
    if raw::execute("CREATE EXTENSION IF NOT EXISTS hstore")
        .run()
        .on(&db)
        .await
        .is_err()
        || raw::execute("CREATE EXTENSION IF NOT EXISTS citext")
            .run()
            .on(&db)
            .await
            .is_err()
    {
        eprintln!("d1030: hstore/citext unavailable on this server; skipped");
        return Ok(None);
    }
    raw::execute("DROP TABLE IF EXISTS d1030_things")
        .run()
        .on(&db)
        .await?;
    raw::execute("DROP TABLE IF EXISTS schema_migrations")
        .run()
        .on(&db)
        .await
        .ok();
    Migrator::new(
        &db,
        Migrations::new().add(20_261_030_000_002, "create", Create),
    )
    .up()
    .await?;
    Ok(Some((db, guard)))
}

/// Drops the table so `DROP EXTENSION citext` elsewhere is not blocked.
async fn finish(db: &Db) -> Result<()> {
    raw::execute("DROP TABLE IF EXISTS d1030_things")
        .run()
        .on(db)
        .await?;
    // The shared database ends up as found: the schema-dump tests expect no extensions.
    for ext in ["hstore", "citext"] {
        raw::execute(&format!("DROP EXTENSION IF EXISTS {ext}"))
            .run()
            .on(db)
            .await?;
    }
    Ok(())
}

fn cycles() -> Vec<Hstore> {
    vec![
        Hstore::new().with("one", "two"),
        Hstore::new().with("a b", "c d"),
        Hstore::new().with("a,b", "c,d"),
        Hstore::new().with("+1", "-2"),
        Hstore::new().with("NULL", "NULL").with_null("real"),
        Hstore::new().with("a=>b", "c=>d"),
        Hstore::new().with("\"q\"", "\\back\\slash\\"),
        Hstore::new().with("multi\nline", "tab\there"),
        Hstore::new().with("héllo", "日本語"),
        Hstore::new().with("{x}", "{y,z}"),
        Hstore::new(),
        Hstore::new().with("", ""),
    ]
}

#[tokio::test]
async fn hstore_cycles_arrays_and_defaults() -> Result<()> {
    let Some((db, _turn)) = pg().await? else {
        return Ok(());
    };
    // The migration enabled the extensions, and the column defaults to an empty store.
    let enabled = db.schema().extensions().await?;
    assert!(enabled.iter().any(|e| e == "hstore") && enabled.iter().any(|e| e == "citext"));
    let defaulted = Thing::new().create().on(&db).await?;
    assert_eq!(
        Thing::find(defaulted.id).on(&db).await?.tags,
        Some(Hstore::new())
    );
    for store in cycles() {
        let row = Thing::new()
            .set(Thing::tags, store.clone())
            .create()
            .on(&db)
            .await?;
        assert_eq!(Thing::find(row.id).on(&db).await?.tags, Some(store));
    }
    // hstore[]: every cycle, a NULL element, and an empty array.
    let all = HstoreArray::of(cycles());
    let with_null = HstoreArray(vec![Some(Hstore::new().with("k", "v")), None]);
    for array in [all, with_null, HstoreArray::default()] {
        let row = Thing::new()
            .set(Thing::payload, array.clone())
            .create()
            .on(&db)
            .await?;
        assert_eq!(Thing::find(row.id).on(&db).await?.payload, Some(array));
    }
    // Dirty tracking: assigning an equal store changes nothing, a different one does.
    let row = Thing::new()
        .set(Thing::tags, Hstore::new().with("a", "b"))
        .create()
        .on(&db)
        .await?;
    let same = row
        .clone()
        .change()
        .set(Thing::tags, Hstore::new().with("a", "b"));
    assert!(!same.has_changes_to_save());
    let other = row.change().set(Thing::tags, Hstore::new().with("a", "c"));
    assert!(other.has_changes_to_save());
    finish(&db).await?;
    Ok(())
}

#[tokio::test]
async fn citext_compares_case_insensitively() -> Result<()> {
    let Some((db, _turn)) = pg().await? else {
        return Ok(());
    };
    let row = Thing::new()
        .set(Thing::label, Citext::new("Cased Text"))
        .create()
        .on(&db)
        .await?;
    // Written case survives the round trip.
    assert_eq!(
        Thing::find(row.id).on(&db).await?.label,
        Some(Citext::new("Cased Text"))
    );
    // `where` matches whatever the case, without `lower()` in the SQL.
    let query = Thing::query().filter(Thing::label.eq(Citext::new("cased text")));
    assert!(!query
        .to_sql(Dialect::Postgres)?
        .to_lowercase()
        .contains("lower("));
    assert_eq!(query.count().on(&db).await?, 1);
    assert!(Citext::new("A").eq_ignore_case(&Citext::new("a")));
    finish(&db).await?;
    Ok(())
}

#[tokio::test]
async fn bit_strings_round_trip_and_enforce_length() -> Result<()> {
    let Some((db, _turn)) = pg().await? else {
        return Ok(());
    };
    // The column default is read back; an unsized column starts NULL.
    let blank = Thing::new().create().on(&db).await?;
    let blank = Thing::find(blank.id).on(&db).await?;
    assert_eq!(blank.a_bit, BitString::parse("00000011"));
    assert_eq!(blank.a_bit_varying, None);
    let row = Thing::new()
        .set(Thing::a_bit, BitString::parse("00001010").unwrap())
        .set(Thing::a_bit_varying, BitString::parse("0101").unwrap())
        .create()
        .on(&db)
        .await?;
    let found = Thing::find(row.id).on(&db).await?;
    assert_eq!(
        found.a_bit.as_ref().map(ToString::to_string).as_deref(),
        Some("00001010")
    );
    assert_eq!(found.a_bit_varying, BitString::parse("0101"));
    let updated = found
        .change()
        .set(Thing::a_bit, BitString::parse("11111111").unwrap())
        .set(Thing::a_bit_varying, BitString::parse("1111").unwrap())
        .update()
        .on(&db)
        .await?;
    let reloaded = Thing::find(updated.id).on(&db).await?;
    assert_eq!(reloaded.a_bit, BitString::parse("11111111"));
    assert_eq!(reloaded.a_bit_varying, BitString::parse("1111"));
    // Wrong lengths are the database's error, not a silent truncation.
    for result in [
        Thing::new()
            .set(Thing::a_bit, BitString::parse("101").unwrap())
            .create()
            .on(&db)
            .await,
        Thing::new()
            .set(Thing::a_bit_varying, BitString::parse("10101").unwrap())
            .create()
            .on(&db)
            .await,
    ] {
        assert!(result.is_err());
    }
    // Not a bit string at all.
    assert!(BitString::parse("FF").is_none());
    assert_eq!(BitString::parse("").map(|b| b.len()), Some(0));
    finish(&db).await?;
    Ok(())
}
