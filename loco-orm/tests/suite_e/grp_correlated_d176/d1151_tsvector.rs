//! `tsvector` (D1151): a full-text document column reads and updates as `'text' 'vector'`
//! (the Rails `full_text_test` shape), with positions and weights kept.

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::pg::Tsvector;
use loco_orm::prelude::*;
use loco_orm::raw;

#[model(table_name = "d1151_tsvectors")]
pub struct Doc {
    pub id: Id<Doc>,
    pub text_vector: Option<Tsvector>,
}

#[tokio::test]
async fn tsvector_round_trip_and_update() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("d1151_tsvector: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    raw::execute("DROP TABLE IF EXISTS d1151_tsvectors")
        .run()
        .on(&db)
        .await?;
    raw::execute("CREATE TABLE d1151_tsvectors (id bigserial PRIMARY KEY, text_vector tsvector)")
        .run()
        .on(&db)
        .await?;

    let doc = Doc::new().create().on(&db).await?;
    assert_eq!(doc.text_vector, None);

    // test_update_tsvector: the server normalises the text it is given.
    let doc = doc
        .change()
        .set(Doc::text_vector, Tsvector::new("'text' 'vector'"))
        .update()
        .on(&db)
        .await?;
    assert_eq!(
        Doc::find(doc.id).on(&db).await?.text_vector,
        Some(Tsvector::new("'text' 'vector'"))
    );

    // Positions and weights survive, and the lexemes come back sorted.
    let doc = doc
        .change()
        .set(
            Doc::text_vector,
            Tsvector::new("'fat':2A,4 'cat':3 'it''s':1C"),
        )
        .update()
        .on(&db)
        .await?;
    assert_eq!(
        Doc::find(doc.id).on(&db).await?.text_vector,
        Some(Tsvector::new("'cat':3 'fat':2A,4 'it''s':1C"))
    );

    raw::execute("DROP TABLE d1151_tsvectors")
        .run()
        .on(&db)
        .await?;
    Ok(())
}
