//! `sqlite3/quoting_test.rb` (`test_quoting_binary_strings`, `test_quoted_time_normalizes_date_qualified_time`)
//! and `postgresql/bytea_test.rb` (`test_binary_columns_are_limitless_the_upper_limit_is_one_GB`,
//! `test_type_cast_binary_converts_the_encoding`, `test_type_case_nil`).

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::error::Dialect;
use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::raw::quoting::quote;
use loco_orm::types::Bind;

#[test]
fn a_binary_string_quotes_as_the_text_it_holds() {
    // The bytes of `"hello"` serialised through the string type quote as `'hello'`.
    let text = String::from_utf8(b"hello".to_vec()).unwrap();
    for d in [Dialect::Sqlite, Dialect::Postgres] {
        assert_eq!(quote(&Bind::Text(text.clone()), d).unwrap(), "'hello'");
    }
}

#[test]
fn a_time_with_a_date_is_pinned_to_2000_01_01() {
    // A date-qualified value reaches the quoting layer as its time of day: the date is dropped
    // and `quoted_time` pins 2000-01-01.
    let stamp = chrono::NaiveDate::from_ymd_opt(2018, 3, 11)
        .unwrap()
        .and_hms_micro_opt(12, 30, 0, 999_999)
        .unwrap();
    for d in [Dialect::Sqlite, Dialect::Postgres] {
        assert_eq!(
            quote(&Bind::Time(stamp.time()), d).unwrap(),
            "'2000-01-01 12:30:00.999999'"
        );
    }
}

#[model(table = "ea_bytea_data_type")]
pub struct ByteaData {
    pub id: Id<ByteaData>,
    pub payload: Option<Vec<u8>>,
}

#[tokio::test]
async fn bytea_is_limitless_and_keeps_its_bytes() -> Result<()> {
    let Ok(url) = std::env::var("ORM_PG_URL") else {
        eprintln!("ea_quoting_bytea_rows: ORM_PG_URL is not set; skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    for ddl in [
        "DROP TABLE IF EXISTS ea_bytea_data_type",
        "CREATE TABLE ea_bytea_data_type (id serial primary key, payload bytea)",
    ] {
        raw::execute(ddl).run(&db).await?;
    }

    // test_type_cast_binary_converts_the_encoding: bytes that are not UTF-8 survive untouched.
    let raw_bytes = vec![0x1F, 0x8B, 0x00, 0xFF, 0xFE];
    let row = ByteaData::new()
        .payload(Some(raw_bytes.clone()))
        .create(&db)
        .await?;
    let again = ByteaData::query()
        .filter(ByteaData::id.eq(row.id))
        .one(&db)
        .await?;
    assert_eq!(again.payload, Some(raw_bytes));

    // test_type_case_nil: NULL reads back as None.
    let nil = ByteaData::new().create(&db).await?;
    assert_eq!(nil.payload, None);

    // test_binary_columns_are_limitless: no `bytea(n)`; a payload far past any small limit fits.
    let big = vec![0xA5u8; 4 * 1024 * 1024];
    let row = ByteaData::new()
        .payload(Some(big.clone()))
        .create(&db)
        .await?;
    let again = ByteaData::query()
        .filter(ByteaData::id.eq(row.id))
        .one(&db)
        .await?;
    assert_eq!(again.payload.map(|p| p.len()), Some(big.len()));

    raw::execute("DROP TABLE ea_bytea_data_type")
        .run(&db)
        .await?;
    Ok(())
}
