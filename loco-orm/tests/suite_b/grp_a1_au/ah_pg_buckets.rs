//! Deferred PostgreSQL buckets (unit AH): `tsvector` and domain columns.
//! Behaviour runs on Postgres when `ORM_PG_URL` is set; SQLite refuses what it cannot do.

#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines
)]

use loco_orm::pg::Tsvector;
use loco_orm::prelude::*;
use loco_orm::raw;

#[model(table_name = "ah_tsvectors")]
pub struct Doc {
    pub id: Id<Doc>,
    pub text_vector: Option<Tsvector>,
}

#[model(table_name = "ah_domains")]
pub struct Priced {
    pub id: Id<Priced>,
    pub price: Option<Decimal>,
}

async fn pg() -> Option<Db> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("ah_pg_buckets: ORM_PG_URL is not set; the Postgres run is skipped");
        return None;
    };
    Some(Db::connect(&url).await.unwrap())
}

// full_text_test.rb:21/31 — a tsvector column reads and writes its text.
#[tokio::test]
async fn tsvector_column_round_trips() {
    let Some(db) = pg().await else { return };
    raw::execute("DROP TABLE IF EXISTS ah_tsvectors")
        .run()
        .on(&db)
        .await
        .unwrap();
    raw::execute("CREATE TABLE ah_tsvectors (id bigserial PRIMARY KEY, text_vector tsvector)")
        .run()
        .on(&db)
        .await
        .unwrap();
    let doc = Doc::new()
        .set(Doc::text_vector, Tsvector::new("'text' 'vector'"))
        .create()
        .on(&db)
        .await
        .unwrap();
    let first = Doc::find(doc.id).on(&db).await.unwrap();
    assert_eq!(first.text_vector, Some(Tsvector::new("'text' 'vector'")));
    let updated = first
        .change()
        .set(Doc::text_vector, Tsvector::new("'new' 'text' 'vector'"))
        .update()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(
        updated.text_vector,
        Some(Tsvector::new("'new' 'text' 'vector'"))
    );
    assert_eq!(
        Doc::find(doc.id).on(&db).await.unwrap().text_vector,
        Some(Tsvector::new("'new' 'text' 'vector'"))
    );
    // positions, weights and quoting come back as PostgreSQL prints them
    let weighted = Doc::new()
        .set(
            Doc::text_vector,
            Tsvector::new("'a':1A,3 'it''s':2B 'b\\\\c':4"),
        )
        .create()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(
        Doc::find(weighted.id).on(&db).await.unwrap().text_vector,
        Some(Tsvector::new("'a':1A,3 'b\\\\c':4 'it''s':2B"))
    );
    raw::execute("DROP TABLE ah_tsvectors")
        .run()
        .on(&db)
        .await
        .unwrap();
}

#[tokio::test]
async fn sqlite_refuses_tsvector() {
    let db = Db::connect("sqlite::memory:").await.unwrap();
    raw::execute(
        "CREATE TABLE ah_tsvectors (id INTEGER PRIMARY KEY AUTOINCREMENT, text_vector TEXT)",
    )
    .run()
    .on(&db)
    .await
    .unwrap();
    assert!(matches!(
        Doc::new()
            .set(Doc::text_vector, Tsvector::new("'a'"))
            .create()
            .on(&db)
            .await,
        Err(Error::Unsupported { .. })
    ));
}

// domain_test.rb:29/39 — a column of a domain over numeric(8,2) acts like its base type.
#[tokio::test]
async fn domain_column_acts_like_its_base_type() {
    let Some(db) = pg().await else { return };
    raw::execute("DROP TABLE IF EXISTS ah_domains")
        .run()
        .on(&db)
        .await
        .unwrap();
    raw::execute("DROP DOMAIN IF EXISTS ah_custom_money")
        .run()
        .on(&db)
        .await
        .unwrap();
    raw::execute("CREATE DOMAIN ah_custom_money AS numeric(8,2)")
        .run()
        .on(&db)
        .await
        .unwrap();
    raw::execute("CREATE TABLE ah_domains (id bigserial PRIMARY KEY, price ah_custom_money)")
        .run()
        .on(&db)
        .await
        .unwrap();
    let blank = Priced::new().create().on(&db).await.unwrap();
    assert_eq!(Priced::find(blank.id).on(&db).await.unwrap().price, None);
    let rec = Priced::find(blank.id).on(&db).await.unwrap();
    rec.change()
        .set(Priced::price, "34.15".parse::<Decimal>().unwrap())
        .update()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(
        Priced::find(blank.id).on(&db).await.unwrap().price,
        Some("34.15".parse::<Decimal>().unwrap())
    );
    // the reflected column names the domain, as Rails' `sql_type` does
    let (ty,) = raw::query::<(String,)>(
        "SELECT domain_name FROM information_schema.columns \
         WHERE table_name = 'ah_domains' AND column_name = 'price'",
    )
    .one()
    .on(&db)
    .await
    .unwrap();
    assert_eq!(ty, "ah_custom_money");
    raw::execute("DROP TABLE ah_domains")
        .run()
        .on(&db)
        .await
        .unwrap();
    raw::execute("DROP DOMAIN ah_custom_money")
        .run()
        .on(&db)
        .await
        .unwrap();
}
