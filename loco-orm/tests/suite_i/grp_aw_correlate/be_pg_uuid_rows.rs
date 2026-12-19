//! Rails `uuid_test` rows no other test pins (D1989): the invalid input kinds that cast to nil,
//! the formats PostgreSQL itself normalises, a uuid primary key and column default made by the
//! database, and a missing uuid key. The live run needs `ORM_PG_URL`.

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::types::{Attr, AttributeInput, UuidAttr};

#[model(table_name = "be_pg_uuids")]
pub struct Item {
    #[primary_key]
    #[column(default)]
    pub id: Uuid,
    pub name: Option<String>,
    #[column(default)]
    pub other_uuid: Uuid,
}

const CANON: &str = "a0eebc99-9c0b-4ef8-bb6d-6bb9bd380a11";

/// `test_acceptable_uuid_regex`: a `to_s`-able object is accepted; an array, hash, number or
/// boolean is not a uuid. Typed: every non-text input casts to nil, text goes through the rules.
#[test]
fn acceptable_inputs() {
    struct Duck(&'static str);
    impl std::fmt::Display for Duck {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str(self.0)
        }
    }
    let want = Uuid::parse_str(CANON).unwrap();
    let cast = |i: AttributeInput| Attr::<UuidAttr>::cast(i).unwrap().map(|a| a.0);
    for ok in [
        "{a0eebc99-9c0b4ef8-bb6d6bb9-bd380a11}",
        // Not RFC 4122 (variant nibble `f`), and PostgreSQL does not care.
        "{a0eebc99-9c0b-4ef8-fb6d-6bb9bd380a11}",
    ] {
        assert!(cast(AttributeInput::Text(ok.into())).is_some(), "{ok}");
    }
    assert_eq!(
        cast(AttributeInput::Text(
            Duck("A0EEBC99-9C0B-4EF8-BB6D-6BB9BD380A11").to_string()
        )),
        Some(want)
    );
    for bad in [
        AttributeInput::Int(0),
        AttributeInput::Float(0.0),
        AttributeInput::Bool(true),
        AttributeInput::Nil,
    ] {
        assert_eq!(cast(bad), None);
    }
    for bad in [
        "Z0000C99-9C0B-4EF8-BB6D-6BB9BD380A11",
        "a0eebc999r0b4ef8ab6d6bb9bd380a11",
        "a0ee-bc99------4ef8-bb6d-6bb9-bd38-0a11",
        "{a0eebc99-bb6d6bb9-bd380a11}",
        "{a0eebc99-9c0b4ef8-bb6d6bb9-bd380a11",
        "a0eebc99-9c0b4ef8-bb6d6bb9-bd380a11}",
        "foobar",
        "",
    ] {
        assert_eq!(cast(AttributeInput::Text(bad.into())), None, "{bad:?}");
    }
}

#[tokio::test]
async fn uuid_rows() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("be_pg_uuid_rows: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    for sql in [
        "DROP TABLE IF EXISTS be_pg_uuids",
        "CREATE TABLE be_pg_uuids (id uuid PRIMARY KEY DEFAULT gen_random_uuid(), \
         name text, other_uuid uuid NOT NULL DEFAULT gen_random_uuid())",
    ] {
        raw::execute(sql).run().on(&db).await?;
    }

    // test_id_is_uuid / test_id_has_a_default / test_auto_create_uuid.
    let cols = db.schema().columns("be_pg_uuids").await?;
    let id = cols.iter().find(|c| c.name == "id").unwrap();
    assert_eq!(id.sql_type, "uuid");
    assert!(id.primary_key);
    let made = Item::new().create().on(&db).await?;
    assert_ne!(made.id, Uuid::nil());
    let again = Item::find(made.id).on(&db).await?;
    assert_ne!(again.other_uuid, Uuid::nil());
    assert_ne!(again.other_uuid, again.id);

    // test_uuid_formats: the server normalises every spelling to the canonical text.
    let want = Uuid::parse_str(CANON).unwrap();
    for (i, spelling) in [
        "A0EEBC99-9C0B-4EF8-BB6D-6BB9BD380A11",
        "{a0eebc99-9c0b-4ef8-bb6d-6bb9bd380a11}",
        "a0eebc999c0b4ef8bb6d6bb9bd380a11",
        "a0ee-bc99-9c0b-4ef8-bb6d-6bb9-bd38-0a11",
        "{a0eebc99-9c0b4ef8-bb6d6bb9-bd380a11}",
    ]
    .into_iter()
    .enumerate()
    {
        let sql = format!("INSERT INTO be_pg_uuids (id, name) VALUES ('{spelling}', 'f{i}')");
        raw::execute(&sql).run().on(&db).await?;
        let row = Item::filter(Item::name.eq(format!("f{i}")))
            .first()
            .on(&db)
            .await?
            .unwrap();
        assert_eq!(row.id, want);
        assert_eq!(row.id.to_string(), CANON);
        raw::execute("DELETE FROM be_pg_uuids WHERE name LIKE 'f%'")
            .run()
            .on(&db)
            .await?;
    }

    // test_find_with_uuid / test_find_by_with_uuid: a key that is not there.
    assert!(Item::find(Uuid::from_u128(123_456)).on(&db).await.is_err());
    assert!(Item::filter(Item::id.eq(Uuid::from_u128(789)))
        .first()
        .on(&db)
        .await?
        .is_none());
    Ok(())
}
