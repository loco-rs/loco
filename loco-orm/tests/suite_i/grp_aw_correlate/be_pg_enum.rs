//! Rails `adapters/postgresql/enum_test.rb`: a model over a PostgreSQL `enum` column.
//! Skipped without `ORM_PG_URL`.

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::prelude::*;
use loco_orm::{raw, Db};

#[db_enum(native = "bpe_mood")]
pub enum Mood {
    Sad,
    Ok,
    Happy,
}

#[model(table_name = "bpe_enums")]
pub struct BpeEnum {
    pub id: Id<BpeEnum>,
    pub current_mood: Option<Mood>,
    pub good_mood: Mood,
}

#[tokio::test]
async fn model_over_a_pg_enum_column() {
    let Ok(url) = crate::common::pg_url() else {
        return;
    };
    let db = Db::connect(&url).await.unwrap();
    for sql in [
        "DROP TABLE IF EXISTS bpe_enums",
        "DROP TYPE IF EXISTS bpe_mood",
        "CREATE TYPE bpe_mood AS ENUM ('sad','ok','happy')",
        "CREATE TABLE bpe_enums (id bigserial PRIMARY KEY, current_mood bpe_mood, \
         good_mood bpe_mood NOT NULL DEFAULT 'happy')",
    ] {
        raw::execute(sql).run().on(&db).await.unwrap();
    }
    // enum_mapping / enum_type_cast: write a variant, read it back.
    let row = BpeEnum::new()
        .set(BpeEnum::current_mood, Some(Mood::Sad))
        .set(BpeEnum::good_mood, Mood::Happy)
        .create()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(row.current_mood, Some(Mood::Sad));
    let row = BpeEnum::find(row.id).on(&db).await.unwrap();
    assert_eq!(row.current_mood, Some(Mood::Sad));
    // update, and assigning nil.
    let row = row
        .change()
        .set(BpeEnum::current_mood, Some(Mood::Happy))
        .update()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(
        BpeEnum::find(row.id).on(&db).await.unwrap().current_mood,
        Some(Mood::Happy)
    );
    let row = row
        .change()
        .set(BpeEnum::current_mood, None)
        .update()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(
        BpeEnum::find(row.id).on(&db).await.unwrap().current_mood,
        None
    );
    raw::execute("DROP TABLE bpe_enums")
        .run()
        .on(&db)
        .await
        .unwrap();
    raw::execute("DROP TYPE bpe_mood")
        .run()
        .on(&db)
        .await
        .unwrap();
}
