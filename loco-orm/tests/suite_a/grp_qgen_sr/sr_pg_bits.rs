//! PostgreSQL `bit` and `bit varying` as Rails reads them (D794): column types with a limit,
//! defaults, round trip, the hex form, a wrong-length value refused, the schema dump.

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::migrate::{Change, DumpOptions, Migrations, Migrator, Schema};
use loco_orm::pg::BitString;
use loco_orm::prelude::*;
use loco_orm::raw;

#[test]
fn bit_text_forms() {
    assert_eq!(
        "00001010".parse::<BitString>().unwrap().to_string(),
        "00001010"
    );
    assert_eq!("0xF".parse::<BitString>().unwrap().to_string(), "1111");
    assert_eq!("xA5".parse::<BitString>().unwrap().to_string(), "10100101");
    assert_eq!("".parse::<BitString>().unwrap().len(), 0);
    assert!("012".parse::<BitString>().is_err());
    assert!("0xZ".parse::<BitString>().is_err());
}

#[model(table_name = "sr_bits")]
pub struct Bits {
    pub id: Id<Bits>,
    pub a_bit: Option<BitString>,
    pub a_bit_varying: Option<BitString>,
    pub another_bit: Option<BitString>,
    pub another_bit_varying: Option<BitString>,
}

struct Create;
impl Change for Create {
    fn change(&self, s: &mut Schema) {
        s.create_table("sr_bits", |t| {
            t.id();
            t.bit("a_bit", 8).default_sql("'00000011'");
            t.bit_varying("a_bit_varying", 4).default_sql("'0011'");
            t.bit_unsized("another_bit").null();
            t.bit_varying_unsized("another_bit_varying").null();
        });
    }
}

async fn sql_type(db: &Db, sql: &str) -> Result<String> {
    let (v,): (String,) = raw::query(sql).one().on(db).await?;
    Ok(v)
}

#[tokio::test]
async fn pg_bits() -> Result<()> {
    let Ok(url) = crate::common::pg_test_url() else {
        eprintln!("sr_pg_bits: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    raw::execute("DROP TABLE IF EXISTS sr_bits")
        .run()
        .on(&db)
        .await?;
    raw::execute("DELETE FROM schema_migrations WHERE version = '20240302000001'")
        .run()
        .on(&db)
        .await
        .ok();
    Migrator::new(
        &db,
        Migrations::new().add(20_240_302_000_001, "create_bits", Create),
    )
    .up()
    .await?;

    // column types and limits come from the database
    let ty = |col: &str| {
        format!(
            "SELECT format_type(atttypid, atttypmod) FROM pg_attribute \
             WHERE attrelid = 'sr_bits'::regclass AND attname = '{col}'"
        )
    };
    assert_eq!(sql_type(&db, &ty("a_bit")).await?, "bit(8)");
    assert_eq!(sql_type(&db, &ty("a_bit_varying")).await?, "bit varying(4)");

    // defaults
    let d = Bits::new().create().on(&db).await?;
    let d = Bits::find(d.id).on(&db).await?;
    assert_eq!(d.a_bit.unwrap().to_string(), "00000011");
    assert_eq!(d.a_bit_varying.unwrap().to_string(), "0011");
    assert!(d.another_bit.is_none() && d.another_bit_varying.is_none());

    // dump
    let dump = db
        .dump_schema(&DumpOptions::new().only(&["sr_bits"]))
        .await?
        .render();
    assert!(dump.contains("t.bit(\"a_bit\", 8)"), "{dump}");
    assert!(
        dump.contains("t.bit_varying(\"a_bit_varying\", 4)"),
        "{dump}"
    );

    // round trip, then an update
    let mut r = Bits::new()
        .set(Bits::a_bit, "00001010".parse::<BitString>().unwrap())
        .set(Bits::a_bit_varying, "0101".parse::<BitString>().unwrap())
        .create()
        .on(&db)
        .await?;
    assert_eq!(r.a_bit.as_ref().unwrap().to_string(), "00001010");
    r = Bits::find(r.id).on(&db).await?;
    assert_eq!(r.a_bit_varying.as_ref().unwrap().to_string(), "0101");
    let r = r
        .change()
        .set(Bits::a_bit, "11111111".parse::<BitString>().unwrap())
        .set(Bits::a_bit_varying, "0xF".parse::<BitString>().unwrap())
        .update()
        .on(&db)
        .await?;
    let r = Bits::find(r.id).on(&db).await?;
    assert_eq!(r.a_bit.unwrap().to_string(), "11111111");
    assert_eq!(r.a_bit_varying.unwrap().to_string(), "1111");

    // a value of the wrong length is the server's error, not a silent cut
    assert!(Bits::new()
        .set(Bits::a_bit, "1111".parse::<BitString>().unwrap())
        .create()
        .on(&db)
        .await
        .is_err());
    assert!(Bits::new()
        .set(Bits::a_bit_varying, "11111".parse::<BitString>().unwrap())
        .create()
        .on(&db)
        .await
        .is_err());
    Ok(())
}

#[tokio::test]
async fn sqlite_refuses() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    raw::execute("CREATE TABLE sr_bits (id INTEGER PRIMARY KEY AUTOINCREMENT, a_bit TEXT, a_bit_varying TEXT, another_bit TEXT, another_bit_varying TEXT)")
        .run().on(&db)
        .await?;
    let err = Bits::new()
        .set(Bits::a_bit, "1".parse::<BitString>().unwrap())
        .create()
        .on(&db)
        .await
        .unwrap_err();
    assert!(matches!(err, Error::Unsupported { .. }), "{err:?}");
    Ok(())
}
