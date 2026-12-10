//! A native PostgreSQL enum column read and written through a `#[db_enum]` model
//! (`adapters/postgresql/enum_test.rb`: `test_column`, `test_enum_defaults`, `test_enum_mapping`,
//! `test_invalid_enum_update`, `test_enum_type_cast`, `test_assigning_enum_to_nil`,
//! `test_works_with_activerecord_enum`).

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::prelude::*;
use loco_orm::raw;

#[db_enum]
pub enum Mood {
    Sad,
    Ok,
    Happy,
}

#[model(table = "ea_postgresql_enums")]
pub struct PgEnum {
    pub id: Id<PgEnum>,
    pub current_mood: Option<Mood>,
}

#[tokio::test]
async fn native_enum_column_round_trips() -> Result<()> {
    let Ok(url) = std::env::var("ORM_PG_URL") else {
        eprintln!("ea_pg_native_enum: ORM_PG_URL is not set; skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    for ddl in [
        "DROP TABLE IF EXISTS ea_postgresql_enums",
        "DROP TYPE IF EXISTS ea_mood",
        "CREATE TYPE ea_mood AS ENUM ('sad', 'ok', 'happy')",
        "CREATE TABLE ea_postgresql_enums (id serial primary key, current_mood ea_mood DEFAULT 'ok')",
    ] {
        raw::execute(ddl).run(&db).await?;
    }

    // test_enum_defaults / test_column: a column default of the enum type reads back as the
    // variant, through a `#[db_enum]` text enum, with no cast in the query.
    let row = PgEnum::new().create(&db).await?;
    assert_eq!(row.current_mood, Some(Mood::Ok));

    // test_enum_mapping: a value written as the enum type reads back as its variant.
    raw::execute("UPDATE ea_postgresql_enums SET current_mood = 'happy'")
        .run(&db)
        .await?;
    let again = PgEnum::query()
        .filter(PgEnum::id.eq(row.id))
        .one(&db)
        .await?;
    assert_eq!(again.current_mood, Some(Mood::Happy));

    // test_assigning_enum_to_nil: NULL reads back as None.
    raw::execute("UPDATE ea_postgresql_enums SET current_mood = NULL")
        .run(&db)
        .await?;
    let again = PgEnum::query()
        .filter(PgEnum::id.eq(row.id))
        .one(&db)
        .await?;
    assert_eq!(again.current_mood, None);

    // test_invalid_enum_update: a value outside the type is an error from the database.
    let bad = raw::execute("UPDATE ea_postgresql_enums SET current_mood = 'angry'")
        .run(&db)
        .await;
    assert!(bad.is_err());

    // A stored label that is not a variant is `Error::Decode`, never a default.
    raw::execute("ALTER TYPE ea_mood ADD VALUE 'furious'")
        .run(&db)
        .await?;
    raw::execute("UPDATE ea_postgresql_enums SET current_mood = 'furious'")
        .run(&db)
        .await?;
    let err = PgEnum::query()
        .filter(PgEnum::id.eq(row.id))
        .one(&db)
        .await
        .unwrap_err();
    assert!(matches!(err, Error::Decode { .. }), "{err:?}");

    // D1955: the model writes the enum column (insert and update) without a cast.
    raw::execute("DELETE FROM ea_postgresql_enums")
        .run(&db)
        .await?;
    let made = PgEnum::new().current_mood(Mood::Sad).create(&db).await?;
    let back = PgEnum::query()
        .filter(PgEnum::id.eq(made.id))
        .one(&db)
        .await?;
    assert_eq!(back.current_mood, Some(Mood::Sad));
    let updated = back.change().current_mood(Mood::Happy).update(&db).await?;
    assert_eq!(updated.current_mood, Some(Mood::Happy));
    let nulled = updated.change().current_mood(None).update(&db).await?;
    assert_eq!(nulled.current_mood, None);

    raw::execute("DROP TABLE ea_postgresql_enums")
        .run(&db)
        .await?;
    raw::execute("DROP TYPE ea_mood").run(&db).await?;
    Ok(())
}
